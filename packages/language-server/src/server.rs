//! The LSP handlers: they forward the notifications to the analysis thread, and turn the
//! requests into queries run there.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use fa_parser::SourceSpan;
use tokio::sync::{mpsc, oneshot};
use tower_lsp::jsonrpc::Result;
use tower_lsp::lsp_types::{
	CodeActionParams, CodeActionProviderCapability, CodeActionResponse, CompletionOptions,
	CompletionParams, CompletionResponse, DidChangeTextDocumentParams, DidChangeWatchedFilesParams,
	DidChangeWatchedFilesRegistrationOptions, DidCloseTextDocumentParams,
	DidOpenTextDocumentParams, DidSaveTextDocumentParams, DocumentFormattingParams,
	DocumentSymbolParams, DocumentSymbolResponse, FileSystemWatcher, FoldingRange,
	FoldingRangeParams, FoldingRangeProviderCapability, GlobPattern, GotoDefinitionParams,
	GotoDefinitionResponse, Hover, HoverContents, HoverParams, HoverProviderCapability,
	InitializeParams, InitializeResult, InitializedParams, Location, MarkupContent, MarkupKind,
	MessageType, OneOf, Range, Registration, SelectionRange, SelectionRangeParams,
	SelectionRangeProviderCapability, SemanticTokens, SemanticTokensFullOptions,
	SemanticTokensOptions, SemanticTokensParams, SemanticTokensResult,
	SemanticTokensServerCapabilities, ServerCapabilities, ServerInfo, TextDocumentSyncCapability,
	TextDocumentSyncKind, TextDocumentSyncOptions, TextDocumentSyncSaveOptions, TextEdit, Url,
	WorkDoneProgressOptions,
};
use tower_lsp::{Client, LanguageServer, LspService};

use crate::analyzer_backend::AnalyzerBackend;
use crate::backend::AnalysisBackend;
use crate::features::{
	completion, diagnostics, folding, formatting, selection, semantic_tokens, symbols,
};
use crate::line_index::{LineIndex, PositionEncoding};
use crate::worker::{self, Message, Options, Outgoing, QueryContext};

/// The language server of Fa.
pub struct FaLanguageServer {
	client: Client,
	worker: Sender<Message>,
	cancel: Option<Arc<AtomicBool>>,
	/// Whether the client can register file watchers after `initialize`.
	can_watch: AtomicBool,
	/// Whether the client applies versioned document edits: the quick fixes
	/// are offered only then (an edit without the version could land on a
	/// newer text).
	versioned_edits: AtomicBool,
}

/// The files whose changes on the disk the server follows: the sources, and the lockfile (the
/// other configuration files are `.fa` files).
pub const WATCHED_FILES: [&str; 2] = ["**/*.fa", "**/dependencies.lock"];

/// The service to serve over a transport, with the analyzer.
pub fn service() -> (LspService<FaLanguageServer>, tower_lsp::ClientSocket) {
	LspService::new(FaLanguageServer::new)
}

impl FaLanguageServer {
	/// A server backed by the analyzer.
	pub fn new(client: Client) -> Self {
		Self::with_backend(client, AnalyzerBackend::new(), Options::default())
	}

	/// A server whose analysis thread runs `backend`. Must be called inside a Tokio runtime.
	pub fn with_backend<B: AnalysisBackend>(client: Client, backend: B, options: Options) -> Self {
		let cancel = backend.cancel_flag();
		let (outgoing, receiver) = mpsc::unbounded_channel();
		let (worker, _) = worker::spawn(backend, options, outgoing);
		tokio::spawn(forward(client.clone(), receiver));
		FaLanguageServer {
			client,
			worker,
			cancel,
			can_watch: AtomicBool::new(false),
			versioned_edits: AtomicBool::new(false),
		}
	}

	fn send(&self, message: Message) {
		// fails only after `shutdown`
		let _ = self.worker.send(message);
	}

	/// Run `query` on the analysis thread, after the edits received before it. `None` when the
	/// document is not open.
	async fn query<R: Send + 'static>(
		&self,
		uri: Url,
		query: impl for<'a> FnOnce(QueryContext<'a>) -> R + Send + 'static,
	) -> Option<R> {
		let (reply, answer) = oneshot::channel();
		self.send(Message::Query {
			uri,
			run: Box::new(move |context| {
				let _ = reply.send(context.map(query));
			}),
		});
		answer.await.ok().flatten()
	}
}

/// Send the messages of the analysis thread to the editor, in order.
async fn forward(client: Client, mut receiver: mpsc::UnboundedReceiver<Outgoing>) {
	while let Some(message) = receiver.recv().await {
		match message {
			Outgoing::Diagnostics {
				uri,
				diagnostics,
				version,
			} => client.publish_diagnostics(uri, diagnostics, version).await,
			Outgoing::Log { kind, message } => client.log_message(kind, message).await,
		}
	}
}

pub fn capabilities(encoding: PositionEncoding, versioned_edits: bool) -> ServerCapabilities {
	ServerCapabilities {
		position_encoding: Some(encoding.kind()),
		text_document_sync: Some(TextDocumentSyncCapability::Options(
			TextDocumentSyncOptions {
				open_close: Some(true),
				change: Some(TextDocumentSyncKind::INCREMENTAL),
				save: Some(TextDocumentSyncSaveOptions::Supported(true)),
				..Default::default()
			},
		)),
		document_symbol_provider: Some(OneOf::Left(true)),
		folding_range_provider: Some(FoldingRangeProviderCapability::Simple(true)),
		selection_range_provider: Some(SelectionRangeProviderCapability::Simple(true)),
		semantic_tokens_provider: Some(SemanticTokensServerCapabilities::SemanticTokensOptions(
			SemanticTokensOptions {
				work_done_progress_options: WorkDoneProgressOptions::default(),
				legend: semantic_tokens::legend(),
				range: Some(false),
				full: Some(SemanticTokensFullOptions::Bool(true)),
			},
		)),
		hover_provider: Some(HoverProviderCapability::Simple(true)),
		definition_provider: Some(OneOf::Left(true)),
		completion_provider: Some(CompletionOptions {
			trigger_characters: Some(vec![".".to_string()]),
			..Default::default()
		}),
		document_formatting_provider: Some(OneOf::Left(true)),
		code_action_provider: versioned_edits.then_some(CodeActionProviderCapability::Simple(true)),
		..Default::default()
	}
}

/// Ask the editor to report the changes of the `WATCHED_FILES` on the disk
/// (`workspace/didChangeWatchedFiles`).
async fn register_watchers(client: Client) {
	let options = DidChangeWatchedFilesRegistrationOptions {
		watchers: WATCHED_FILES
			.iter()
			.map(|glob| FileSystemWatcher {
				glob_pattern: GlobPattern::String(glob.to_string()),
				kind: None,
			})
			.collect(),
	};
	let registration = Registration {
		id: "fa-watched-files".to_string(),
		method: "workspace/didChangeWatchedFiles".to_string(),
		register_options: serde_json::to_value(options).ok(),
	};
	if let Err(error) = client.register_capability(vec![registration]).await {
		client
			.log_message(
				MessageType::WARNING,
				format!("The changes of the files on the disk are not followed: {error}"),
			)
			.await;
	}
}

/// The range of a span of any document: an open one, or else the file on disk.
fn range_in(context: &QueryContext<'_>, uri: &Url, span: SourceSpan) -> Option<Range> {
	if let Some(document) = context.documents.get(uri) {
		return Some(document.range(span, context.encoding));
	}
	let text = std::fs::read_to_string(uri.to_file_path().ok()?).ok()?;
	Some(LineIndex::new(&text).range(&text, span, context.encoding))
}

#[tower_lsp::async_trait]
impl LanguageServer for FaLanguageServer {
	async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
		let supported = params
			.capabilities
			.general
			.as_ref()
			.and_then(|general| general.position_encodings.as_deref());
		let encoding = PositionEncoding::negotiate(supported);
		self.send(Message::Configure { encoding });
		let can_watch = params
			.capabilities
			.workspace
			.as_ref()
			.and_then(|workspace| workspace.did_change_watched_files.as_ref())
			.and_then(|watched| watched.dynamic_registration)
			.unwrap_or(false);
		self.can_watch.store(can_watch, Ordering::SeqCst);
		let versioned_edits = params
			.capabilities
			.workspace
			.as_ref()
			.and_then(|workspace| workspace.workspace_edit.as_ref())
			.and_then(|edit| edit.document_changes)
			.unwrap_or(false);
		self.versioned_edits
			.store(versioned_edits, Ordering::SeqCst);
		Ok(InitializeResult {
			capabilities: capabilities(encoding, versioned_edits),
			server_info: Some(ServerInfo {
				name: "fa-language-server".to_string(),
				version: Some(env!("CARGO_PKG_VERSION").to_string()),
			}),
		})
	}

	async fn initialized(&self, _: InitializedParams) {
		if self.can_watch.load(Ordering::SeqCst) {
			// the editor answers the registration later: don't hold the notification
			tokio::spawn(register_watchers(self.client.clone()));
		}
		self.client
			.log_message(MessageType::INFO, "The Fa language server is ready")
			.await;
	}

	async fn shutdown(&self) -> Result<()> {
		self.send(Message::Shutdown);
		Ok(())
	}

	// the notifications are sent to the analysis thread before any `.await`, so that they keep
	// the order in which they arrived

	async fn did_open(&self, params: DidOpenTextDocumentParams) {
		let document = params.text_document;
		self.send(Message::Open {
			uri: document.uri,
			text: document.text,
			version: document.version,
		});
	}

	async fn did_change(&self, params: DidChangeTextDocumentParams) {
		if let Some(cancel) = &self.cancel {
			cancel.store(true, Ordering::SeqCst);
		}
		self.send(Message::Change {
			uri: params.text_document.uri,
			version: params.text_document.version,
			changes: params.content_changes,
		});
	}

	async fn did_save(&self, params: DidSaveTextDocumentParams) {
		self.send(Message::Save {
			uri: params.text_document.uri,
		});
	}

	async fn did_close(&self, params: DidCloseTextDocumentParams) {
		self.send(Message::Close {
			uri: params.text_document.uri,
		});
	}

	async fn did_change_watched_files(&self, params: DidChangeWatchedFilesParams) {
		self.send(Message::Watched {
			changes: params.changes,
		});
	}

	async fn document_symbol(
		&self,
		params: DocumentSymbolParams,
	) -> Result<Option<DocumentSymbolResponse>> {
		Ok(self
			.query(params.text_document.uri, |context| {
				let tree = context.tree?;
				Some(DocumentSymbolResponse::Nested(symbols::document_symbols(
					tree,
					context.document,
					context.encoding,
				)))
			})
			.await
			.flatten())
	}

	async fn folding_range(&self, params: FoldingRangeParams) -> Result<Option<Vec<FoldingRange>>> {
		Ok(self
			.query(params.text_document.uri, |context| {
				Some(folding::folding_ranges(context.tree?, context.document))
			})
			.await
			.flatten())
	}

	async fn semantic_tokens_full(
		&self,
		params: SemanticTokensParams,
	) -> Result<Option<SemanticTokensResult>> {
		Ok(self
			.query(params.text_document.uri, |context| {
				let data = semantic_tokens::semantic_tokens(
					context.tree?,
					context.document,
					context.encoding,
				);
				Some(SemanticTokensResult::Tokens(SemanticTokens {
					result_id: None,
					data,
				}))
			})
			.await
			.flatten())
	}

	async fn selection_range(
		&self,
		params: SelectionRangeParams,
	) -> Result<Option<Vec<SelectionRange>>> {
		let positions = params.positions;
		Ok(self
			.query(params.text_document.uri, move |context| {
				let tree = context.tree?;
				Some(
					positions
						.iter()
						.map(|position| {
							let offset = context.document.offset(*position, context.encoding);
							selection::selection_range(
								tree,
								context.document,
								offset,
								context.encoding,
							)
						})
						.collect(),
				)
			})
			.await
			.flatten())
	}

	async fn hover(&self, params: HoverParams) -> Result<Option<Hover>> {
		let position = params.text_document_position_params;
		Ok(self
			.query(position.text_document.uri, move |context| {
				let offset = context.document.offset(position.position, context.encoding);
				let hover = context.backend.hover(context.uri, offset)?;
				Some(Hover {
					contents: HoverContents::Markup(MarkupContent {
						kind: MarkupKind::Markdown,
						value: hover.markdown,
					}),
					range: hover
						.span
						.map(|span| context.document.range(span, context.encoding)),
				})
			})
			.await
			.flatten())
	}

	async fn goto_definition(
		&self,
		params: GotoDefinitionParams,
	) -> Result<Option<GotoDefinitionResponse>> {
		let position = params.text_document_position_params;
		Ok(self
			.query(position.text_document.uri, move |context| {
				let offset = context.document.offset(position.position, context.encoding);
				let target = context.backend.definition(context.uri, offset)?;
				let range = range_in(&context, &target.uri, target.name_span)?;
				Some(GotoDefinitionResponse::Scalar(Location::new(
					target.uri, range,
				)))
			})
			.await
			.flatten())
	}

	async fn formatting(&self, params: DocumentFormattingParams) -> Result<Option<Vec<TextEdit>>> {
		// the options of the editor (tab size, spaces) are ignored: Fa has one format
		Ok(self
			.query(params.text_document.uri, |context| {
				formatting::format_document(context.document, context.encoding)
			})
			.await
			.flatten())
	}

	async fn completion(&self, params: CompletionParams) -> Result<Option<CompletionResponse>> {
		let position = params.text_document_position;
		Ok(self
			.query(position.text_document.uri, move |context| {
				let offset = context.document.offset(position.position, context.encoding);
				let names = context.backend.completions(context.uri, offset);
				CompletionResponse::Array(completion::completion_items(
					&context.document.text,
					offset,
					names,
				))
			})
			.await)
	}

	async fn code_action(&self, params: CodeActionParams) -> Result<Option<CodeActionResponse>> {
		if !self.versioned_edits.load(Ordering::SeqCst) {
			return Ok(None);
		}
		Ok(self
			.query(params.text_document.uri, move |context| {
				context
					.backend
					.diagnostics(context.uri)
					.iter()
					.flat_map(|diagnostic| {
						diagnostics::code_actions(
							diagnostic,
							context.uri,
							context.document,
							params.range,
							params.context.only.as_deref(),
							context.encoding,
							|uri| context.documents.get(uri),
						)
					})
					.collect()
			})
			.await)
	}
}
