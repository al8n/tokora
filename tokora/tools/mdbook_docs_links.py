#!/usr/bin/env python3
"""mdbook preprocessor: turn the guide's rustdoc intra-doc links into links the book can follow.

The guide chapters are the single source for both rustdoc and this book, so their API links are
written as rustdoc intra-doc links (`[`Input`](crate::Input)`). rustdoc resolves and
validates those under `-D warnings`; mdbook would render them as dead links. This rewrites them:

  crate::guide::chNN_x, super::chNN_x  ->  chNN_x.md            (sibling chapter, in-book)
  ... the same with `#heading-anchor`  ->  chNN_x.md#heading-anchor
  everything else                      ->  a docs.rs URL

Every other target must appear in DOCS_RS_MAP below. An unmapped `crate::` target FAILS THE BUILD
rather than shipping a dead link -- so a new link in the guide forces a new map entry here.

The map is not guesswork: each value was resolved against real `cargo doc` output and accepted
only if it matched an href rustdoc itself emitted for that link, which is why re-exports point at
their canonical module (`crate::Input` -> `input/struct.Input.html`, *not*
`struct.Input.html`) and required trait methods use `#tymethod.` rather than `#method.`.

To refresh after an API move: RUSTDOCFLAGS= cargo doc -p tokora --all-features --no-deps, then
compare the hrefs under target/doc/tokora/guide/*/index.html with the values below.
"""

import json
import re
import sys

DOCS_RS = "https://docs.rs/tokora/latest/tokora/"

# rustdoc-verified: crate:: path -> page (+anchor) under https://docs.rs/tokora/latest/tokora/.
# An absolute http(s) value is used verbatim.
DOCS_RS_MAP = {
  "crate::input::Balance": "input/enum.Balance.html",
  "crate::parse::Check": "parse/trait.Check.html",
  "crate::input::DelimClass": "input/trait.DelimClass.html",
  "crate::input::DropPolicy": "input/trait.DropPolicy.html",
  "crate::Ahead": "input/struct.Ahead.html",
  "crate::Answer": "emitter/type.Answer.html",
  "crate::Aside": "lexer/enum.Aside.html",
  "crate::Aside::error": "lexer/enum.Aside.html#method.error",
  "crate::Aside::halt": "lexer/enum.Aside.html#method.halt",
  "crate::Aside::token": "lexer/enum.Aside.html#method.token",
  "crate::Checkpoint": "input/struct.Checkpoint.html",
  "crate::Emitter::bind": "emitter/trait.Emitter.html#method.bind",
  "crate::Emitter::lexer_error": "emitter/trait.Emitter.html#tymethod.lexer_error",
  "crate::Emitter::mark": "emitter/trait.Emitter.html#tymethod.mark",
  "crate::Emitter::problem": "emitter/trait.Emitter.html#method.problem",
  "crate::Emitter::rewind": "emitter/trait.Emitter.html#tymethod.rewind",
  "crate::Emitter::skipped": "emitter/trait.Emitter.html#method.skipped",
  "crate::Emitter::token": "emitter/trait.Emitter.html#method.token",
  "crate::Ending": "emitter/enum.Ending.html",
  "crate::Failure": "failure/enum.Failure.html",
  "crate::Fatal": "emitter/struct.Fatal.html",
  "crate::FatalContext": "context/type.FatalContext.html",
  "crate::Halt": "failure/enum.Halt.html",
  "crate::Heap": "memory/struct.Heap.html",
  "crate::input::Hole": "input/struct.Hole.html",
  "crate::input::Hole::skipped": "input/struct.Hole.html#method.skipped",
  "crate::input::Hole::span": "input/struct.Hole.html#method.span",
  "crate::Input": "input/struct.Input.html",
  "crate::Input::ahead": "input/struct.Input.html#method.ahead",
  "crate::Input::alloc": "input/struct.Input.html#method.alloc",
  "crate::Input::attempt": "input/struct.Input.html#method.attempt",
  "crate::Input::begin": "input/struct.Input.html#method.begin",
  "crate::Input::begin_point": "input/struct.Input.html#method.begin_point",
  "crate::Input::begin_stacked": "input/struct.Input.html#method.begin_stacked",
  "crate::Input::begin_with": "input/struct.Input.html#method.begin_with",
  "crate::Input::boxed": "input/struct.Input.html#method.boxed",
  "crate::Input::commit": "input/struct.Input.html#method.commit",
  "crate::Input::commit_point": "input/struct.Input.html#method.commit_point",
  "crate::Input::descend": "input/struct.Input.html#method.descend",
  "crate::Input::eat": "input/struct.Input.html#method.eat",
  "crate::Input::emit": "input/struct.Input.html#method.emit",
  "crate::Input::expect": "input/struct.Input.html#method.expect",
  "crate::Input::kinds": "input/struct.Input.html#method.kinds",
  "crate::Input::levels_left": "input/struct.Input.html#method.levels_left",
  "crate::Input::lexer_error": "input/struct.Input.html#method.lexer_error",
  "crate::Input::lift_stop": "input/struct.Input.html#method.lift_stop",
  "crate::Input::list_with_capacity": "input/struct.Input.html#method.list_with_capacity",
  "crate::Input::new": "input/struct.Input.html#method.new",
  "crate::Input::next": "input/struct.Input.html#method.next",
  "crate::Input::points": "input/struct.Input.html#method.points",
  "crate::Input::pratt": "input/struct.Input.html#method.pratt",
  "crate::Input::pratt_with_min_precedence": "input/struct.Input.html#method.pratt_with_min_precedence",
  "crate::Input::push_into": "input/struct.Input.html#method.push_into",
  "crate::Input::refused_items": "input/struct.Input.html#method.refused_items",
  "crate::Input::restore": "input/struct.Input.html#method.restore",
  "crate::Input::resume": "input/struct.Input.html#method.resume",
  "crate::Input::resume_at": "input/struct.Input.html#method.resume_at",
  "crate::Input::rollback_point": "input/struct.Input.html#method.rollback_point",
  "crate::Input::save": "input/struct.Input.html#method.save",
  "crate::Input::seal": "input/struct.Input.html#method.seal",
  "crate::Input::set_state": "input/struct.Input.html#method.set_state",
  "crate::Input::skip_while": "input/struct.Input.html#method.skip_while",
  "crate::Input::sync_balanced": "input/struct.Input.html#method.sync_balanced",
  "crate::Input::text": "input/struct.Input.html#method.text",
  "crate::Input::try_attempt": "input/struct.Input.html#method.try_attempt",
  "crate::Input::try_expect": "input/struct.Input.html#method.try_expect",
  "crate::Input::try_expect_take": "input/struct.Input.html#method.try_expect_take",
  "crate::Input::warn": "input/struct.Input.html#method.warn",
  "crate::Lexer": "lexer/trait.Lexer.html",
  "crate::Lexer::Scratch": "lexer/trait.Lexer.html#associatedtype.Scratch",
  "crate::Lexer#contract": "lexer/trait.Lexer.html#contract",
  "crate::Limits": "input/struct.Limits.html",
  "crate::Limits::is_final": "input/struct.Limits.html#structfield.is_final",
  "crate::Limits::items": "input/struct.Limits.html#structfield.items",
  "crate::Memory": "memory/trait.Memory.html",
  "crate::PResult": "failure/type.PResult.html",
  "crate::Lexer::State": "lexer/trait.Lexer.html#associatedtype.State",
  "crate::Lexer::scan": "lexer/trait.Lexer.html#tymethod.scan",
  "crate::span::Located": "span/struct.Located.html",
  "crate::ParseAttempt": "parse/enum.ParseAttempt.html",
  "crate::ParseAttempt::Decline": "parse/enum.ParseAttempt.html#variant.Decline",
  "crate::Context": "context/trait.Context.html",
  "crate::CstEmitter": "emitter/trait.CstEmitter.html",
  # `cst_demote` is the trait's required method, so rustdoc anchors it as `#tymethod.`, not
  # `#method.` like its defaulted siblings. Re-defaulting it would move the anchor.
  "crate::CstEmitter::cst_demote": "emitter/trait.CstEmitter.html#tymethod.cst_demote",
  "crate::CstEmitter::cst_mark": "emitter/trait.CstEmitter.html#method.cst_mark",
  "crate::CstEmitter::cst_start_at": "emitter/trait.CstEmitter.html#method.cst_start_at",
  "crate::ParseInput": "parse/trait.ParseInput.html",
  "crate::ParseInput::and_then": "parse/trait.ParseInput.html#method.and_then",
  "crate::ParseInput::by_ref": "parse/trait.ParseInput.html#method.by_ref",
  "crate::ParseInput::filter": "parse/trait.ParseInput.html#method.filter",
  "crate::ParseInput::filter_map": "parse/trait.ParseInput.html#method.filter_map",
  "crate::ParseInput::fold_while": "parse/trait.ParseInput.html#method.fold_while",
  "crate::ParseInput::ignore_then": "parse/trait.ParseInput.html#method.ignore_then",
  "crate::ParseInput::ignored": "parse/trait.ParseInput.html#method.ignored",
  "crate::ParseInput::inplace_recover": "parse/trait.ParseInput.html#method.inplace_recover",
  "crate::ParseInput::list_until": "parse/trait.ParseInput.html#method.list_until",
  "crate::ParseInput::located": "parse/trait.ParseInput.html#method.located",
  "crate::ParseInput::map": "parse/trait.ParseInput.html#method.map",
  "crate::ParseInput::padded": "parse/trait.ParseInput.html#method.padded",
  "crate::ParseInput::parse_input": "parse/trait.ParseInput.html#tymethod.parse_input",
  "crate::ParseInput::peek_then": "parse/trait.ParseInput.html#method.peek_then",
  "crate::ParseInput::recover": "parse/trait.ParseInput.html#method.recover",
  "crate::ParseInput::repeated_while": "parse/trait.ParseInput.html#method.repeated_while",
  "crate::ParseInput::separated1_by": "parse/trait.ParseInput.html#method.separated1_by",
  "crate::ParseInput::separated_while": "parse/trait.ParseInput.html#method.separated_while",
  "crate::ParseInput::skip_then_retry": "parse/trait.ParseInput.html#method.skip_then_retry",
  "crate::ParseInput::sliced": "parse/trait.ParseInput.html#method.sliced",
  "crate::ParseInput::spanned": "parse/trait.ParseInput.html#method.spanned",
  "crate::ParseInput::then": "parse/trait.ParseInput.html#method.then",
  "crate::ParseInput::then_ignore": "parse/trait.ParseInput.html#method.then_ignore",
  "crate::ParseInput::then_value": "parse/trait.ParseInput.html#method.then_value",
  "crate::ParseInput::unwrap": "parse/trait.ParseInput.html#method.unwrap",
  "crate::ParseInput::validate": "parse/trait.ParseInput.html#method.validate",
  "crate::ParseState": "parse/struct.ParseState.html",
  "crate::ParserContext": "context/struct.ParserContext.html",
  "crate::Parts": "input/struct.Parts.html",
  "crate::Problem": "problem/trait.Problem.html",
  "crate::ProblemKind": "problem/enum.ProblemKind.html",
  "crate::Ring": "memory/struct.Ring.html",
  "crate::Scan": "lexer/enum.Scan.html",
  "crate::Scan::looked": "lexer/enum.Scan.html#method.looked",
  "crate::Silent": "emitter/struct.Silent.html",
  "crate::input::SessionPointId": "input/struct.SessionPointId.html",
  "crate::parse::Require": "parse/trait.Require.html",
  "crate::input::SavepointId": "input/struct.SavepointId.html",
  "crate::SimpleSpan": "span/struct.SimpleSpan.html",
  "crate::Slice": "slice/trait.Slice.html",
  "crate::lexer::SliceOf": "lexer/type.SliceOf.html",
  "crate::Source": "source/trait.Source.html",
  "crate::Span": "span/trait.Span.html",
  "crate::input::StackedTransaction": "input/struct.StackedTransaction.html",
  "crate::input::StackedTransaction::release": "input/struct.StackedTransaction.html#method.release",
  "crate::input::StackedTransaction::rollback_to": "input/struct.StackedTransaction.html#method.rollback_to",
  "crate::input::StackedTransaction::savepoint": "input/struct.StackedTransaction.html#method.savepoint",
  "crate::state::State::check": "state/trait.State.html#tymethod.check",
  "crate::Token": "token/trait.Token.html",
  "crate::Token::Kind": "token/trait.Token.html#associatedtype.Kind",
  "crate::Token::SURFACES_TRIVIA": "token/trait.Token.html#associatedconstant.SURFACES_TRIVIA",
  "crate::Token::is_trivia": "token/trait.Token.html#tymethod.is_trivia",
  "crate::Tokens": "lexer/struct.Tokens.html",
  "crate::Transaction": "input/struct.Transaction.html",
  "crate::Transaction::commit": "input/struct.Transaction.html#method.commit",
  "crate::Transaction::rollback": "input/struct.Transaction.html#method.rollback",
  "crate::TryParseInput": "parse/trait.TryParseInput.html",
  "crate::TryParseInput::accepted": "parse/trait.TryParseInput.html#method.accepted",
  "crate::TryParseInput::fold": "parse/trait.TryParseInput.html#method.fold",
  "crate::TryParseInput::repeated": "parse/trait.TryParseInput.html#method.repeated",
  "crate::TryParseInput::rfold": "parse/trait.TryParseInput.html#method.rfold",
  "crate::TryParseInput::separated": "parse/trait.TryParseInput.html#method.separated",
  "crate::TryParseInput::separated_by_comma": "parse/trait.TryParseInput.html#method.separated_by_comma",
  "crate::TryParseInput::try_fold": "parse/trait.TryParseInput.html#method.try_fold",
  "crate::Verbose": "emitter/struct.Verbose.html",
  "crate::Verbose::by_place": "emitter/struct.Verbose.html#method.by_place",
  "crate::Verbose::diagnostics": "emitter/struct.Verbose.html#method.diagnostics",
  "crate::Verbose::errors": "emitter/struct.Verbose.html#method.errors",
  "crate::Verbose::has_errors": "emitter/struct.Verbose.html#method.has_errors",
  "crate::Verbose::into_errors": "emitter/struct.Verbose.html#method.into_errors",
  "crate::Verbose::skipped": "emitter/struct.Verbose.html#method.skipped",
  "crate::Verbose::warnings": "emitter/struct.Verbose.html#method.warnings",
  "crate::alloc": "alloc/index.html",
  "crate::conformance": "conformance/index.html",
  "crate::conformance::Cuts": "conformance/struct.Cuts.html",
  "crate::conformance::Harness": "conformance/struct.Harness.html",
  "crate::conformance::emitter_forgets": "conformance/fn.emitter_forgets.html",
  "crate::conformance::memory_keeps_order": "conformance/fn.memory_keeps_order.html",
  "crate::conformance::wrapper_forwards": "conformance/fn.wrapper_forwards.html",
  "crate::conformance::Harness::run": "conformance/struct.Harness.html#method.run",
  "crate::conformance::Harness::run_cut": "conformance/struct.Harness.html#method.run_cut",
  "crate::conformance::Harness::run_moved": "conformance/struct.Harness.html#method.run_moved",
  "crate::container::Container": "container/trait.Container.html",
  "crate::cst": "cst/index.html",
  "crate::cst::CastNode": "cst/trait.CastNode.html",
  "crate::cst::CastNode::cast_node": "cst/trait.CastNode.html#tymethod.cast_node",
  "crate::cst::Cst": "cst/struct.Cst.html",
  "crate::cst::Cst::finish": "cst/struct.Cst.html#method.finish",
  "crate::cst::Cst::finish_partial": "cst/struct.Cst.html#method.finish_partial",
  "crate::cst::Cst::with_max_tree_depth": "cst/struct.Cst.html#method.with_max_tree_depth",
  "crate::cst::Element": "cst/trait.Element.html",
  "crate::cst::FinishError": "cst/enum.FinishError.html",
  "crate::cst::FinishError::MismatchedFinish": "cst/enum.FinishError.html#variant.MismatchedFinish",
  "crate::cst::FinishError::NoSource": "cst/enum.FinishError.html#variant.NoSource",
  "crate::cst::FinishError::StaleDemote": "cst/enum.FinishError.html#variant.StaleDemote",
  "crate::cst::FinishError::TooDeep": "cst/enum.FinishError.html#variant.TooDeep",
  "crate::cst::FinishError::UncoveredGap": "cst/enum.FinishError.html#variant.UncoveredGap",
  "crate::cst::FinishError::UnpairedSettle": "cst/enum.FinishError.html#variant.UnpairedSettle",
  "crate::cst::MAX_TREE_DEPTH": "cst/constant.MAX_TREE_DEPTH.html",
  "crate::cst::Node": "cst/trait.Node.html",
  "crate::cst::Node::try_cast_node": "cst/trait.Node.html#tymethod.try_cast_node",
  "crate::cst::NodeChildren": "cst/struct.NodeChildren.html",
  "crate::cst::Sink": "cst/struct.Sink.html",
  "crate::cst::Sink::inner_ref": "cst/struct.Sink.html#method.inner_ref",
  "crate::cst::SinkMark": "cst/struct.SinkMark.html",
  "crate::cst::parse_lossless": "cst/fn.parse_lossless.html",
  "crate::cst::SyntaxTreeBuilder": "cst/struct.SyntaxTreeBuilder.html",
  "crate::cst::Token": "cst/trait.Token.html",
  "crate::cst::TriviaPolicy": "cst/enum.TriviaPolicy.html",
  "crate::cst::cast::child": "cst/cast/fn.child.html",
  "crate::cst::cast::children": "cst/cast/fn.children.html",
  "crate::cst::SyntaxError": "cst/enum.SyntaxError.html",
  "crate::cst::CompletedMarker": "cst/struct.CompletedMarker.html",
  "crate::cst::EventMark": "cst/struct.EventMark.html",
  "crate::cst::Marker": "cst/struct.Marker.html",
  "crate::cst::TOMBSTONE": "cst/constant.TOMBSTONE.html",
  "crate::delimiter::DelimiterKind": "delimiter/enum.DelimiterKind.html",
  "crate::emitter": "emitter/index.html",
  "crate::emitter::Diagnostic": "emitter/struct.Diagnostic.html",
  "crate::emitter::DiagnosticKind": "emitter/enum.DiagnosticKind.html",
  "crate::emitter::Diagnostics": "emitter/struct.Diagnostics.html",
  "crate::emitter::Severity": "emitter/enum.Severity.html",
  "crate::error::ErrorNode": "error/trait.ErrorNode.html",
  "crate::error::IncompleteSyntax": "error/struct.IncompleteSyntax.html",
  "crate::error::IncompleteSyntax::new": "error/struct.IncompleteSyntax.html#method.new",
  "crate::error::IncompleteSyntax::push": "error/struct.IncompleteSyntax.html#method.push",
  "crate::error::Invalid": "error/struct.Invalid.html",
  "crate::error::Malformed": "error/struct.Malformed.html",
  "crate::error::NonAssociativeChain": "error/struct.NonAssociativeChain.html",
  "crate::error::Unclosed": "error/struct.Unclosed.html",
  "crate::error::Unclosed::kind": "error/struct.Unclosed.html#method.kind",
  "crate::error::Undelimited": "error/struct.Undelimited.html",
  "crate::error::UnexpectedEnd": "error/struct.UnexpectedEnd.html",
  "crate::error::UnexpectedEnd::eolhs_of": "error/struct.UnexpectedEnd.html#method.eolhs_of",
  "crate::error::UnexpectedEnd::eorhs_of": "error/struct.UnexpectedEnd.html#method.eorhs_of",
  "crate::error::UnexpectedEoLhs": "error/type.UnexpectedEoLhs.html",
  "crate::error::UnexpectedEoRhs": "error/type.UnexpectedEoRhs.html",
  "crate::error::UnexpectedEot": "error/type.UnexpectedEot.html",
  "crate::error::UnknownLexeme": "error/struct.UnknownLexeme.html",
  "crate::error::Unopened": "error/struct.Unopened.html",
  "crate::error::Unterminated": "error/struct.Unterminated.html",
  "crate::error::FullContainer": "error/struct.FullContainer.html",
  "crate::error::MissingSyntax": "error/struct.MissingSyntax.html",
  "crate::error::TooFew": "error/struct.TooFew.html",
  "crate::error::TooMany": "error/struct.TooMany.html",
  "crate::error::UnexpectedToken": "error/struct.UnexpectedToken.html",
  "crate::fuzz": "fuzz/index.html",
  "crate::fuzz::run_case": "fuzz/fn.run_case.html",
  "crate::fuzz::run_seeds": "fuzz/fn.run_seeds.html",
  "crate::input::Budget": "input/enum.Budget.html",
  "crate::input::Missed": "input/struct.Missed.html",
  "crate::input::PartialSession": "input/struct.PartialSession.html",
  "crate::input::PartialSession::parse_lossless": "input/struct.PartialSession.html#method.parse_lossless",
  "crate::input::PartialSession::parse_lossless_in": "input/struct.PartialSession.html#method.parse_lossless_in",
  "crate::keyword!": "macro.keyword.html",
  "crate::combinator::labelled": "combinator/fn.labelled.html",
  "crate::lexer::LogosLexer": "lexer/struct.LogosLexer.html",
  # `pub use logos_0_16 as logos;` is an extern-crate re-export: rustdoc emits no page for it, so
  # point at the crate the prose actually means.
  "crate::logos": "https://docs.rs/logos/latest/logos/",
  "crate::problem": "problem/index.html",
  "crate::problem::Between": "problem/enum.Between.html",
  "crate::problem::Leading": "problem/enum.Leading.html",
  "crate::problem::MissingSeparator": "problem/struct.MissingSeparator.html",
  "crate::problem::Trailing": "problem/enum.Trailing.html",
  "crate::problem::UnexpectedSeparator": "problem/struct.UnexpectedSeparator.html",
  "crate::combinator": "combinator/index.html",
  "crate::parse::Action": "parse/enum.Action.html",
  "crate::parse::ParseTokenChoice::fused_dispatch_on_kind": "parse/trait.ParseTokenChoice.html#method.fused_dispatch_on_kind",
  "crate::parse::ParseChoice::dispatch_on_kind": "parse/trait.ParseChoice.html#method.dispatch_on_kind",
  "crate::parse::ParseChoice::peek_then_choice": "parse/trait.ParseChoice.html#method.peek_then_choice",
  "crate::parse::ParseChoice::peek_then_try_choice": "parse/trait.ParseChoice.html#method.peek_then_try_choice",
  "crate::combinator::RETRY_READS_AT_FIRST": "combinator/constant.RETRY_READS_AT_FIRST.html",
  "crate::combinator::RETRY_READS_PER_TOKEN": "combinator/constant.RETRY_READS_PER_TOKEN.html",
  "crate::pratt::Flat": "pratt/struct.Flat.html",
  "crate::pratt::Flat::bare": "pratt/struct.Flat.html#method.bare",
  "crate::pratt::Flat::folding": "pratt/struct.Flat.html#method.folding",
  "crate::pratt::Flat::max_depth": "pratt/struct.Flat.html#method.max_depth",
  "crate::pratt::Flat::parse_into": "pratt/struct.Flat.html#method.parse_into",
  "crate::pratt::Flat::stack_in": "pratt/struct.Flat.html#method.stack_in",
  "crate::pratt::Flat::with_cst_kind": "pratt/struct.Flat.html#method.with_cst_kind",
  "crate::pratt::Flat::with_stack": "pratt/struct.Flat.html#method.with_stack",
  "crate::pratt::Pratt": "pratt/struct.Pratt.html",
  "crate::pratt::Pratt::with_cst_kinds": "pratt/struct.Pratt.html#method.with_cst_kinds",
  "crate::pratt::PrattInfix": "pratt/enum.PrattInfix.html",
  "crate::pratt::PrattHandler": "pratt/trait.PrattHandler.html",
  "crate::pratt::PrattLHS": "pratt/enum.PrattLHS.html",
  "crate::pratt::PrattLHS::Operand": "pratt/enum.PrattLHS.html#variant.Operand",
  "crate::pratt::PrattLHS::Prefix": "pratt/enum.PrattLHS.html#variant.Prefix",
  "crate::pratt::PrattPower": "pratt/trait.PrattPower.html",
  "crate::pratt::PrattRHS": "pratt/enum.PrattRHS.html",
  "crate::pratt::PrattRHS::End": "pratt/enum.PrattRHS.html#variant.End",
  "crate::pratt::PrattResolver": "pratt/struct.PrattResolver.html",
  "crate::pratt::PrattTable": "pratt/struct.PrattTable.html",
  "crate::pratt::Precedenced": "pratt/struct.Precedenced.html",
  "crate::parse::parse": "parse/fn.parse.html",
  "crate::parse::parse_in": "parse/fn.parse_in.html",
  "crate::parse::parse_with": "parse/fn.parse_with.html",
  "crate::combinator::angles": "combinator/fn.angles.html",
  "crate::combinator::any": "combinator/fn.any.html",
  "crate::combinator::braces": "combinator/fn.braces.html",
  "crate::combinator::brackets": "combinator/fn.brackets.html",
  "crate::combinator::delimited": "combinator/fn.delimited.html",
  "crate::combinator::delimited(": "combinator/fn.delimited.html",
  "crate::combinator::dispatch_take": "combinator/fn.dispatch_take.html",
  "crate::combinator::empty": "combinator/fn.empty.html",
  "crate::combinator::expect": "combinator/fn.expect.html",
  "crate::combinator::fail": "combinator/fn.fail.html",
  "crate::combinator::ident": "combinator/fn.ident.html",
  "crate::combinator::just": "combinator/fn.just.html",
  "crate::combinator::keyword": "combinator/fn.keyword.html",
  "crate::combinator::keyword_exact": "combinator/fn.keyword_exact.html",
  "crate::combinator::list": "combinator/fn.list.html",
  "crate::combinator::node": "combinator/fn.node.html",
  "crate::combinator::node(": "combinator/fn.node.html",
  "crate::combinator::node_at": "combinator/fn.node_at.html",
  "crate::combinator::node_at(": "combinator/fn.node_at.html",
  "crate::combinator::node_opt": "combinator/fn.node_opt.html",
  "crate::combinator::node_opt(": "combinator/fn.node_opt.html",
  "crate::combinator::opt": "combinator/fn.opt.html",
  "crate::combinator::parens": "combinator/fn.parens.html",
  "crate::combinator::punct": "combinator/fn.punct.html",
  "crate::pratt::pratt": "pratt/fn.pratt.html",
  "crate::pratt::flat": "pratt/fn.flat.html",
  "crate::combinator::separated1": "combinator/fn.separated1.html",
  "crate::combinator::todo": "combinator/fn.todo.html",
  "crate::combinator::try_delimited": "combinator/fn.try_delimited.html",
  "crate::combinator::try_dispatch_take": "combinator/fn.try_dispatch_take.html",
  "crate::combinator::try_expect": "combinator/fn.try_expect.html",
  "crate::combinator::try_ident_list": "combinator/fn.try_ident_list.html",
  "crate::punct": "punct/index.html",
  "crate::punct::Angle": "punct/struct.Angle.html",
  "crate::punct::Brace": "punct/struct.Brace.html",
  "crate::punct::Bracket": "punct/struct.Bracket.html",
  "crate::punct::Colon": "punct/struct.Colon.html",
  "crate::punct::Comma": "punct/struct.Comma.html",
  "crate::punct::Pair": "punct/trait.Pair.html",
  "crate::punct::Pair::KIND": "punct/trait.Pair.html#associatedconstant.KIND",
  "crate::punct::Pair::name": "punct/trait.Pair.html#tymethod.name",
  "crate::punct::Paren": "punct/struct.Paren.html",
  "crate::punct::Punct": "punct/trait.Punct.html",
  "crate::punctuator": "macro.punctuator.html",
  "crate::select": "macro.select.html",
  "crate::slice::Sliced": "slice/struct.Sliced.html",
  "crate::span::AsSpan": "span/trait.AsSpan.html",
  "crate::span::IntoSpan": "span/trait.IntoSpan.html",
  "crate::span::Spanned": "span/struct.Spanned.html",
  "crate::state::RecursionLimiter::PARSE_DEFAULT_DEPTH": "state/struct.RecursionLimiter.html#associatedconstant.PARSE_DEFAULT_DEPTH",
  "crate::syntax": "syntax/index.html",
  "crate::syntax::AstNode": "syntax/trait.AstNode.html",
  "crate::syntax::Language": "syntax/trait.Language.html",
  "crate::syntax::Syntax": "syntax/trait.Syntax.html",
  "crate::token::IdentifierToken": "token/trait.IdentifierToken.html",
  "crate::token::KeywordToken": "token/trait.KeywordToken.html",
  "crate::token::KeywordToken::keyword": "token/trait.KeywordToken.html#tymethod.keyword",
  "crate::token::LitToken": "token/trait.LitToken.html",
  "crate::token::PrattToken": "token/trait.PrattToken.html",
  "crate::token::PunctuatorToken": "token/trait.PunctuatorToken.html",
  "crate::combinator::traced": "combinator/fn.traced.html",
  "crate::combinator::until": "combinator/fn.until.html",
  "crate::combinator::until_head": "combinator/fn.until_head.html",
  "crate::try_select": "macro.try_select.html",
  "crate::types": "types/index.html",
  "crate::types::Ident": "types/struct.Ident.html",
  "crate::types::IdentList": "types/struct.IdentList.html",
  "crate::types::Keyword": "types/struct.Keyword.html",
  "crate::types::Lit": "types/struct.Lit.html",
  "crate::types::LitBinary": "types/struct.LitBinary.html",
  "crate::types::LitBool": "types/struct.LitBool.html",
  "crate::types::LitByte": "types/struct.LitByte.html",
  "crate::types::LitByteString": "types/struct.LitByteString.html",
  "crate::types::LitChar": "types/struct.LitChar.html",
  "crate::types::LitDecimal": "types/struct.LitDecimal.html",
  "crate::types::LitFalse": "types/struct.LitFalse.html",
  "crate::types::LitFloat": "types/struct.LitFloat.html",
  "crate::types::LitHex": "types/struct.LitHex.html",
  "crate::types::LitHexFloat": "types/struct.LitHexFloat.html",
  "crate::types::LitMultilineString": "types/struct.LitMultilineString.html",
  "crate::types::LitNull": "types/struct.LitNull.html",
  "crate::types::LitOctal": "types/struct.LitOctal.html",
  "crate::types::LitRawString": "types/struct.LitRawString.html",
  "crate::types::LitString": "types/struct.LitString.html",
  "crate::types::LitTrue": "types/struct.LitTrue.html",
  "crate::types::Recoverable": "types/enum.Recoverable.html",
  "crate::utils::CharLen": "utils/trait.CharLen.html",
  "crate::utils::CowSlice": "utils/type.CowSlice.html",
  "crate::utils::CowStr": "utils/type.CowStr.html",
  "crate::utils::Delimited": "utils/struct.Delimited.html",
  "crate::utils::EscapedLexeme": "utils/struct.EscapedLexeme.html",
  "crate::utils::Expected": "utils/enum.Expected.html",
  "crate::utils::Expected::one": "utils/enum.Expected.html#method.one",
  "crate::utils::Expected::one_of": "utils/enum.Expected.html#method.one_of",
  "crate::utils::ArrayDeque": "utils/struct.ArrayDeque.html",
  "crate::utils::IntoComponents": "utils/trait.IntoComponents.html",
  "crate::utils::IsAsciiChar": "utils/trait.IsAsciiChar.html",
  "crate::utils::Lexeme": "utils/enum.Lexeme.html",
  "crate::utils::MultiCharEscape": "utils/struct.MultiCharEscape.html",
  "crate::utils::PositionedChar": "utils/struct.PositionedChar.html",
  "crate::utils::SingleCharEscape": "utils/struct.SingleCharEscape.html",
  # `pub use typenum` is an extern-crate re-export: rustdoc emits no page for it, so point at the
  # crate the prose actually means.
  "crate::utils::typenum": "https://docs.rs/typenum/latest/typenum/",
  "crate::combinator::while_head": "combinator/fn.while_head.html",
  "crate::combinator::while_kind": "combinator/fn.while_kind.html",
  "crate::repetition::Repetition": "repetition/struct.Repetition.html",
  "crate::repetition::Repetition::delimited": "repetition/struct.Repetition.html#method.delimited",
  "crate::utils::DisplayCompact": "utils/trait.DisplayCompact.html",
  "crate::utils::DisplayHuman": "utils/trait.DisplayHuman.html",
  "crate::utils::DisplayPretty": "utils/trait.DisplayPretty.html",
  "crate::utils::DisplaySDL": "utils/trait.DisplaySDL.html",
  "crate::utils::DisplaySyntaxTree": "utils/trait.DisplaySyntaxTree.html",
  "crate::utils::HumanDisplay": "utils/struct.HumanDisplay.html",
  "crate::utils::Ignored": "utils/struct.Ignored.html",
}

# `[text](crate::path)` / `[text](super::path)` -- the two intra-doc link spellings the guide uses.
LINK = re.compile(r"\[([^\]]*)\]\((crate::[^)\s]+|super::[^)\s]+)\)")
# A guide chapter, addressed either absolutely or from a sibling chapter's own module scope, and
# optionally a heading inside it (`super::ref_pratt#recursion-limits`). The anchor belongs to the
# chapter link, not to some separate target: without the trailing group the whole spelling falls
# through to DOCS_RS_MAP, and every value there sends the reader OUT to docs.rs -- the wrong
# destination for a link from one chapter of this book to a heading in another.
CHAPTER = re.compile(r"^(?:crate::guide::|super::)((?:ch\d{2}|arch|ref|recipe)_\w+)(#[\w-]+)?$")
# The two prefixes a chapter link is spelled with. No DOCS_RS_MAP key uses either, so a target
# that starts with one and that CHAPTER still rejects is a malformed chapter link -- a different
# failure from a `crate::` item missing its map entry, and one no map entry can fix.
CHAPTER_PREFIX = ("crate::guide::", "super::")

errors = set()


def rewrite(target: str) -> str:
  chapter = CHAPTER.match(target)
  if chapter:
    return f"{chapter.group(1)}.md{chapter.group(2) or ''}"
  page = DOCS_RS_MAP.get(target)
  if page is None:
    errors.add(target)
    return target
  return page if page.startswith("http") else DOCS_RS + page


def convert(content: str) -> str:
  out = LINK.sub(lambda m: f"[{m.group(1)}]({rewrite(m.group(2))})", content)
  # Belt and braces: nothing of the intra-doc form may survive into the rendered book.
  errors.update(re.findall(r"\]\(((?:crate|super)::[^)\s]+)\)", out))
  return out


def walk(items):
  for item in items:
    chapter = item.get("Chapter") if isinstance(item, dict) else None
    if chapter is None:
      continue  # Separator / PartTitle
    chapter["content"] = convert(chapter["content"])
    walk(chapter.get("sub_items") or chapter.get("items") or [])


def main() -> int:
  if len(sys.argv) > 2 and sys.argv[1] == "supports":
    return 0  # every renderer

  _context, book = json.load(sys.stdin)
  # mdbook >= 0.5 calls the top-level list `items`; 0.4 called it `sections`.
  items = book.get("items")
  if items is None:
    items = book.get("sections")
  if items is None:
    print(f"mdbook_docs_links: unrecognised book shape: {sorted(book)}", file=sys.stderr)
    return 1
  walk(items)

  if errors:
    # Two different failures, and the repair for one is wrong for the other: a chapter link added
    # to DOCS_RS_MAP would resolve, and would send the reader out of the book to docs.rs for a
    # link that should have landed on a heading two chapters over. Report them apart.
    chapters = sorted(t for t in errors if t.startswith(CHAPTER_PREFIX))
    items = sorted(t for t in errors if not t.startswith(CHAPTER_PREFIX))
    if items:
      print(
        "mdbook_docs_links: the guide links to items with no entry in DOCS_RS_MAP, which would "
        "render as dead links in the book. Add them to tokora/tools/mdbook_docs_links.py:",
        file=sys.stderr,
      )
      for target in items:
        print(f"  {target}", file=sys.stderr)
    if chapters:
      print(
        "mdbook_docs_links: the guide spells these as links to another guide chapter, and this "
        "tool could not parse them. Do NOT add them to DOCS_RS_MAP: every entry there points out "
        "to docs.rs, and a chapter link has to stay inside the book. The accepted spelling is "
        "`super::<chapter>` or `crate::guide::<chapter>`, where <chapter> is a chNN_/arch_/ref_/"
        "recipe_ file, optionally followed by `#heading-anchor`. Correct the target, or widen "
        "CHAPTER in tokora/tools/mdbook_docs_links.py:",
        file=sys.stderr,
      )
      for target in chapters:
        print(f"  {target}", file=sys.stderr)
    return 1

  json.dump(book, sys.stdout)
  return 0


if __name__ == "__main__":
  sys.exit(main())
