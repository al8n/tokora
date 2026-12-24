# Today's tree tests over `tokora::next` (to be removed before the merge)

Expectations are not changed. "Gone" means that the subject does not exist in the new layer.

## Moved and failing

- `parser_node::raw_interleaved_bracket_exits_panic_in_debug`: expected a panic with "closings
  INTERLEAVE instead of nesting"; got "cst_demote below a closing event this mark's node did not
  open: the node was finished or demoted already, or one around it was demoted first".

## Not moved

- `parser_node::pratt_with_cst_kinds_*` (2): the new expression engines have no `with_cst_kinds`.
- `parser_node::a_handle_raised_lexer_error_reports_without_licensing_the_gap`: the input has no door
  that raises a lexer error over a span of the caller's.
- `parser_node::an_orphan_view_wrapper_carries_a_foreign_lexer_error_but_licenses_no_gap`: there is
  no view of the emitter.

## Changed in form

- `parser_node`: the raw bracket calls are `inp.cst_*` (they went through `ParseState`, which has
  none now).
