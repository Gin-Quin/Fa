//! Conversion of the backend's diagnostics (byte spans) to LSP diagnostics,
//! and of their fixes to quick fixes.

use std::collections::HashMap;

use tower_lsp::lsp_types::{
	CodeAction, CodeActionKind, CodeActionOrCommand, Diagnostic, DiagnosticRelatedInformation,
	DiagnosticSeverity, DiagnosticTag, Location, NumberOrString, Range, TextEdit, Url,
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

/// The quick fixes of a diagnostic of the document `uri` when it touches
/// `range` (the selection of the editor): one action per fix, all its edits
/// applied at once.
pub fn code_actions<'a>(
	diagnostic: &FileDiagnostic,
	uri: &Url,
	document: &Document,
	range: Range,
	encoding: PositionEncoding,
	find_document: impl Fn(&Url) -> Option<&'a Document>,
) -> Vec<CodeActionOrCommand> {
	if diagnostic.fixes.is_empty() {
		return Vec::new();
	}
	let converted = to_lsp_diagnostic(diagnostic, document, encoding, find_document);
	if converted.range.start > range.end || range.start > converted.range.end {
		return Vec::new();
	}
	diagnostic
		.fixes
		.iter()
		.map(|fix| {
			let edits = fix
				.edits
				.iter()
				.map(|edit| TextEdit {
					range: document.range(edit.span, encoding),
					new_text: edit.new_text.clone(),
				})
				.collect();
			CodeActionOrCommand::CodeAction(CodeAction {
				title: fix.title.clone(),
				kind: Some(CodeActionKind::QUICKFIX),
				diagnostics: Some(vec![converted.clone()]),
				edit: Some(WorkspaceEdit {
					changes: Some(HashMap::from([(uri.clone(), edits)])),
					..Default::default()
				}),
				is_preferred: Some(true),
				..Default::default()
			})
		})
		.collect()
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
		let actions = code_actions(
			diagnostic,
			&uri,
			&document,
			range,
			PositionEncoding::Utf16,
			|_| None,
		);
		let [CodeActionOrCommand::CodeAction(action)] = actions.as_slice() else {
			panic!("{actions:?}")
		};
		assert_eq!(action.title, "Write `try` before `await`");
		let edits = &action.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri];
		assert_eq!(
			edits,
			&[
				TextEdit {
					range: Range::new(Position::new(1, 56), Position::new(1, 56)),
					new_text: "try ".into()
				},
				TextEdit {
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
		// another line: no action
		let elsewhere = Range::new(Position::new(0, 0), Position::new(0, 3));
		let actions = code_actions(
			diagnostic,
			&uri,
			&document,
			elsewhere,
			PositionEncoding::Utf16,
			|_| None,
		);
		assert!(actions.is_empty());
	}
}
