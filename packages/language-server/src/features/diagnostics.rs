//! Conversion of the backend's diagnostics (byte spans) to LSP diagnostics,
//! and of their fixes to quick fixes.

use tower_lsp::lsp_types::{
	CodeAction, CodeActionKind, CodeActionOrCommand, Diagnostic, DiagnosticRelatedInformation,
	DiagnosticSeverity, DiagnosticTag, DocumentChanges, Location, NumberOrString, OneOf,
	OptionalVersionedTextDocumentIdentifier, Position, Range, TextDocumentEdit, TextEdit, Url,
	WorkspaceEdit,
};

use crate::backend::{FileDiagnostic, Severity};
use crate::document::Document;
use crate::line_index::PositionEncoding;

/// Convert a diagnostic of `document`. The related information in other documents is kept
/// only for the documents `find_document` knows (their positions need their text).
pub fn to_lsp_diagnostic<'a>(
	diagnostic: &FileDiagnostic,
	document: &Document,
	encoding: PositionEncoding,
	find_document: impl Fn(&Url) -> Option<&'a Document>,
) -> Diagnostic {
	let related: Vec<DiagnosticRelatedInformation> = diagnostic
		.related
		.iter()
		.filter_map(|related| {
			let related_document = find_document(&related.uri)?;
			Some(DiagnosticRelatedInformation {
				location: Location::new(
					related.uri.clone(),
					related_document.range(related.span, encoding),
				),
				message: related.message.clone(),
			})
		})
		.collect();
	Diagnostic {
		range: document.range(diagnostic.span, encoding),
		severity: Some(match diagnostic.severity {
			Severity::Error => DiagnosticSeverity::ERROR,
			Severity::Warning => DiagnosticSeverity::WARNING,
			Severity::Information => DiagnosticSeverity::INFORMATION,
			Severity::Hint => DiagnosticSeverity::HINT,
		}),
		code: diagnostic.code.clone().map(NumberOrString::String),
		source: Some("fa".to_string()),
		message: diagnostic.message.clone(),
		related_information: if related.is_empty() {
			None
		} else {
			Some(related)
		},
		tags: diagnostic
			.unnecessary
			.then(|| vec![DiagnosticTag::UNNECESSARY]),
		..Default::default()
	}
}

/// The quick fixes of a diagnostic of the document `uri` when it is under
/// `range` (the selection or the caret of the editor) and `only` (the kinds
/// asked for, all without it) admits quick fixes: one action per fix, its
/// edits tied to the version of the document their ranges were computed for.
pub fn code_actions<'a>(
	diagnostic: &FileDiagnostic,
	uri: &Url,
	document: &Document,
	range: Range,
	only: Option<&[CodeActionKind]>,
	encoding: PositionEncoding,
	find_document: impl Fn(&Url) -> Option<&'a Document>,
) -> Vec<CodeActionOrCommand> {
	let quick_fixes = only.is_none_or(|kinds| {
		kinds
			.iter()
			.any(|kind| kind.as_str().is_empty() || *kind == CodeActionKind::QUICKFIX)
	});
	if diagnostic.fixes.is_empty() || !quick_fixes {
		return Vec::new();
	}
	let converted = to_lsp_diagnostic(diagnostic, document, encoding, find_document);
	if !under(converted.range, range) {
		return Vec::new();
	}
	diagnostic
		.fixes
		.iter()
		.map(|fix| {
			let edits = fix
				.edits
				.iter()
				.map(|edit| {
					OneOf::Left(TextEdit {
						range: document.range(edit.span, encoding),
						new_text: edit.new_text.clone(),
					})
				})
				.collect();
			let changes = DocumentChanges::Edits(vec![TextDocumentEdit {
				text_document: OptionalVersionedTextDocumentIdentifier {
					uri: uri.clone(),
					version: Some(document.version),
				},
				edits,
			}]);
			CodeActionOrCommand::CodeAction(CodeAction {
				title: fix.title.clone(),
				kind: Some(CodeActionKind::QUICKFIX),
				diagnostics: Some(vec![converted.clone()]),
				edit: Some(WorkspaceEdit {
					document_changes: Some(changes),
					..Default::default()
				}),
				is_preferred: Some(true),
				..Default::default()
			})
		})
		.collect()
}

/// Whether the editor's selection (or caret) is on a diagnostic's range,
/// both half-open: a caret right after the diagnostic is not on it.
fn under(diagnostic: Range, selection: Range) -> bool {
	match (
		selection.start == selection.end,
		diagnostic.start == diagnostic.end,
	) {
		(true, true) => selection.start == diagnostic.start,
		(true, false) => diagnostic.start <= selection.start && selection.start < diagnostic.end,
		(false, true) => selection.start <= diagnostic.start && diagnostic.start < selection.end,
		(false, false) => selection.start < diagnostic.end && diagnostic.start < selection.end,
	}
}

#[cfg(test)]
mod tests {
	use fa_parser::SourceSpan;
	use tower_lsp::lsp_types::{Position, Range};

	use super::*;
	use crate::backend::RelatedInformation;

	fn uri(name: &str) -> Url {
		Url::parse(&format!("file:///project/{name}")).unwrap()
	}

	fn diagnostic(span: SourceSpan) -> FileDiagnostic {
		FileDiagnostic {
			severity: Severity::Error,
			code: None,
			message: "Unexpected token".to_string(),
			span,
			related: Vec::new(),
			unnecessary: false,
			fixes: Vec::new(),
		}
	}

	#[test]
	fn converts_the_span_with_the_encoding() {
		let document = Document::new("let s = \"😀\" )".to_string(), 1);
		let span = SourceSpan::new(15, 16);
		let converted = to_lsp_diagnostic(
			&diagnostic(span),
			&document,
			PositionEncoding::Utf16,
			|_| None,
		);
		assert_eq!(
			converted.range,
			Range::new(Position::new(0, 13), Position::new(0, 14))
		);
		assert_eq!(converted.severity, Some(DiagnosticSeverity::ERROR));
		assert_eq!(converted.source.as_deref(), Some("fa"));
		assert_eq!(converted.code, None);
		assert_eq!(converted.tags, None);
		let converted =
			to_lsp_diagnostic(&diagnostic(span), &document, PositionEncoding::Utf8, |_| {
				None
			});
		assert_eq!(
			converted.range,
			Range::new(Position::new(0, 15), Position::new(0, 16))
		);
	}

	#[test]
	fn severities_codes_and_tags() {
		let document = Document::new("let a = 1".to_string(), 1);
		let mut warning = diagnostic(SourceSpan::new(4, 5));
		warning.severity = Severity::Hint;
		warning.code = Some("W-DECL-1".to_string());
		warning.unnecessary = true;
		let converted = to_lsp_diagnostic(&warning, &document, PositionEncoding::Utf16, |_| None);
		assert_eq!(converted.severity, Some(DiagnosticSeverity::HINT));
		assert_eq!(
			converted.code,
			Some(NumberOrString::String("W-DECL-1".to_string()))
		);
		assert_eq!(converted.tags, Some(vec![DiagnosticTag::UNNECESSARY]));
	}

	#[test]
	fn related_information_in_known_documents_only() {
		let document = Document::new("let a = (\n".to_string(), 1);
		let other = Document::new("é\nb".to_string(), 1);
		let mut with_related = diagnostic(SourceSpan::new(10, 10));
		with_related.related = vec![
			RelatedInformation {
				uri: uri("a.fa"),
				span: SourceSpan::new(8, 9),
				message: "opened here".to_string(),
			},
			RelatedInformation {
				uri: uri("b.fa"),
				span: SourceSpan::new(3, 4),
				message: "declared here".to_string(),
			},
			RelatedInformation {
				uri: uri("closed.fa"),
				span: SourceSpan::new(0, 1),
				message: "unknown".to_string(),
			},
		];
		let converted = to_lsp_diagnostic(
			&with_related,
			&document,
			PositionEncoding::Utf16,
			|uri| match uri.path() {
				"/project/a.fa" => Some(&document),
				"/project/b.fa" => Some(&other),
				_ => None,
			},
		);
		let related = converted.related_information.unwrap();
		assert_eq!(related.len(), 2);
		assert_eq!(related[0].location.range.start, Position::new(0, 8));
		assert_eq!(related[1].location.uri, uri("b.fa"));
		assert_eq!(related[1].location.range.start, Position::new(1, 0));
		assert_eq!(converted.range.start, Position::new(1, 0));
	}

	/// The fix of `E-ERR-8` is offered where the diagnostic is, in the
	/// positions of the editor, and leaves no diagnostic once applied.
	#[test]
	fn a_fix_is_a_quick_fix_of_the_range_of_its_diagnostic() {
		use std::sync::Arc;

		use crate::backend::AnalysisBackend;

		let uri = uri("main.fa");
		let source = "async function one = (): Integer throws ParseError => try Integer.parse(\"1\")\n\
			async function total = (): Integer throws ParseError => await try one()\n";
		let document = Document::new(source.into(), 1);
		let mut backend = crate::analyzer_backend::AnalyzerBackend::new();
		backend.set_document(&uri, Arc::from(source));
		let diagnostics = backend.diagnostics(&uri);
		let [diagnostic] = diagnostics.as_slice() else {
			panic!("{diagnostics:?}")
		};
		let range = Range::new(Position::new(1, 56), Position::new(1, 56));
		let actions = |range: Range, only: Option<&[CodeActionKind]>| {
			code_actions(
				diagnostic,
				&uri,
				&document,
				range,
				only,
				PositionEncoding::Utf16,
				|_| None,
			)
		};
		let found = actions(range, Some(&[CodeActionKind::QUICKFIX]));
		let [CodeActionOrCommand::CodeAction(action)] = found.as_slice() else {
			panic!("{found:?}")
		};
		assert_eq!(action.title, "Write `try` before `await`");
		let Some(DocumentChanges::Edits(changes)) = &action.edit.as_ref().unwrap().document_changes
		else {
			panic!("{action:?}")
		};
		let [change] = changes.as_slice() else {
			panic!("{changes:?}")
		};
		// tied to the version the ranges were computed for
		assert_eq!(change.text_document.version, Some(1));
		let edits: Vec<&TextEdit> = change
			.edits
			.iter()
			.map(|edit| match edit {
				OneOf::Left(edit) => edit,
				OneOf::Right(annotated) => &annotated.text_edit,
			})
			.collect();
		assert_eq!(
			edits,
			[
				&TextEdit {
					range: Range::new(Position::new(1, 56), Position::new(1, 56)),
					new_text: "try ".into()
				},
				&TextEdit {
					range: Range::new(Position::new(1, 62), Position::new(1, 66)),
					new_text: String::new()
				}
			]
		);
		let mut fixed = source.to_string();
		for edit in edits.iter().rev() {
			let start = document.offset(edit.range.start, PositionEncoding::Utf16);
			let end = document.offset(edit.range.end, PositionEncoding::Utf16);
			fixed.replace_range(start..end, &edit.new_text);
		}
		backend.set_document(&uri, Arc::from(fixed));
		assert_eq!(backend.diagnostics(&uri), Vec::new());
		// elsewhere, right after the diagnostic (its end is excluded), or
		// when other kinds than quick fixes are asked for: no action
		assert!(actions(Range::new(Position::new(0, 0), Position::new(0, 3)), None).is_empty());
		let end = Position::new(1, 71);
		assert!(actions(Range::new(end, end), None).is_empty());
		let before = Position::new(1, 70);
		assert_eq!(actions(Range::new(before, before), None).len(), 1);
		assert!(actions(range, Some(&[CodeActionKind::REFACTOR])).is_empty());
	}
}
