# Today's tree tests over `tokora::next` (to be removed before the merge)

Expectations are not changed. "Gone" means that the subject does not exist in the new layer.

## Moved and failing

- `parser_node::raw_interleaved_bracket_exits_panic_in_debug`: expected a panic with "closings
  INTERLEAVE instead of nesting"; got "cst_demote below a closing event this mark's node did not
  open: the node was finished or demoted already, or one around it was demoted first".

- `src/next/cst/tests/moved.rs` (from `cst/sink/tests.rs`, 61 moved, 6 fail):
  - `a_second_demote_of_one_mark_panics_in_debug`: expected "a DOUBLE demote";
    `demote_of_a_finished_start_panics_in_debug`: expected "already took its SUCCESS exit"; both got
    "cst_demote below a closing event this mark's node did not open: ...".
  - `start_at_on_a_demoted_start_mark_panics`, `start_at_on_an_up_front_start_mark_panics`: expected
    "came from `cst_start`", got "stale EventMark: this mark no longer names a live tombstone. ...".
  - `cst_finish_debug_asserts_on_genuine_global_underflow_across_a_checkpoint`: expected "global
    underflow", got "cst_finish with no open node: its start was rolled back, or there was none".
  - `tombstone_mapper_asserts_at_emission_in_every_build`: expected a panic "reserved tombstone
    kind" when the token is told; got none (the mapper runs when the tree is made).

- `pratt_flat_cst::an_error_of_the_loop_leaves_no_node` (the full stack half): expected
  `Ok(Err(Halted(Depth { at: 4 })))` and then the rest of the input drained; got `Err(Halted(Depth
  { at: 4 }))` from the drain: the stop of a full stack stays, though section 4 of the design says
  that `Halt::Depth` does not.

## Not moved

- `pratt_flat_cst::a_stop_met_crossing_leading_trivia_is_terminal`: a scanner trip is no terminal
  error any more.
- `cst_resource_trips` (6): they read the count of trips, which is gone.

- `cst/sink/tests.rs`, 130 of 191:
  - 72 read the events or the sink's private counts: the new log is private to `next/cst/log.rs`.
    They go on running over the old sink, whose `finish` the new log shares.
  - 21 go through the old input or channels of the old emitter, and 10 stand on fixtures of the old
    input or of other lexers (7 floors and ways back, 2 byte sources, 1 profile): not ported yet.
  - 26 censuses, mark journals, the emitter kit, forwarding and public-bound cells, and 1 over the
    old `Marker` typestate.

- `parser_node::a_handle_raised_lexer_error_reports_without_licensing_the_gap`: the input has no door
  that raises a lexer error over a span of the caller's.
- `parser_node::an_orphan_view_wrapper_carries_a_foreign_lexer_error_but_licenses_no_gap`: there is
  no view of the emitter.

- `cst/tests.rs`, `cst/cast/tests.rs`, `cst/event/tests.rs`, `cst/error/*/tests.rs`: they test code
  that stays as it is. Nothing to move.

## Changed in form

- `pratt_flat_cst::an_error_of_the_loop_leaves_no_node`: `Fail::Full` is `Halt::Depth` (1).

- `parser_node`: the raw bracket calls are `inp.cst_*` (they went through `ParseState`, which has
  none now).
