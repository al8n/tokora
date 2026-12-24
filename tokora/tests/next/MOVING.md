# Today's tree tests over `tokora::next` (to be removed before the merge)

Expectations are not changed. "Gone" means that the subject does not exist in the new layer.
All 191 cells of `cst/sink/tests.rs` are accounted for: 154 moved, 10 gone, 27 censuses, journals
and kits (below).

## Moved and failing

- `next::cst::tests::moved::driven::a_point_committed_in_a_declined_scope_keeps_the_floor_it_raised`:
  expected no token left to wrap; got the panic "session point settled out of order: ..." from
  `commit_point` inside the scope (a point settles at the level at which it was begun).
- `next::cst::log::tests::moved::reserved_kind_is_refused_at_finish`: expected
  `ReservedKind { index: 0 }`, got `InvalidDialectKind { index: 0, kind: 65535 }`: the kind that
  the mapper gives is held against the validator first.
- `next::cst::tests::moved::tombstone_mapper_asserts_at_emission_in_every_build`: expected a panic
  "reserved tombstone kind" when the token is told; got none (the mapper runs when the tree is made).
- `parser_node::raw_interleaved_bracket_exits_panic_in_debug`: expected "closings INTERLEAVE instead
  of nesting"; got "... two raw nodes whose closings INTERLEAVE. The inner one is demoted first".
- `pratt_flat_cst::an_error_of_the_loop_leaves_no_node` (the full stack half): expected
  `Ok(Err(Halted(Depth { at: 4 })))` and then the rest drained into the tree; got
  `Err(Halted(Depth { at: 4 }))` from the drain: the stop of a full stack stays.

## Not moved

- `parser_node::a_handle_raised_lexer_error_reports_without_licensing_the_gap`,
  `...only_the_input_layers_lexer_error_carries_a_coverage_span` (sink): no door raises a lexer
  error over a span of the caller's.
- `parser_node::an_orphan_view_wrapper_carries_a_foreign_lexer_error_but_licenses_no_gap`: there is
  no view of the emitter.
- `sink_bound_to_a_foreign_source_is_refused`, `sink_bound_to_a_prefix_of_the_parsed_source_is_refused`,
  `sink_bound_to_a_longer_extent_than_the_parse_is_accepted_at_the_seam`: the input hands its source
  to the sink, and nothing is compared.
- `open_chain_search_*` (2), `measure_demote_wall_at_the_recorded_size`: the log keeps no search
  structure over the open nodes.
- `restore_unchecked_is_not_transactional_across_the_settle_wall`: checkpoint ids are gone.
- `abandoned_session_points_drop_their_emitter_marks`: there is no handle whose end drops a point.
- `permitted_inspection_through_a_shared_sink_reference_moves_no_floor`: it reads `bound_source`, and
  the sink (not the log) is its subject.
- `pratt_flat_cst::a_stop_met_crossing_leading_trivia_is_terminal`: a scanner trip is no terminal
  error any more.
- `cst_resource_trips` (6): they read the count of trips, which is gone.
- `cst/tests.rs`, `cst/cast/tests.rs`, `cst/event/tests.rs`, `cst/error/*/tests.rs`: they test code
  that stays as it is. Nothing to move.

## Changed in form

- `pratt_flat_cst::an_error_of_the_loop_leaves_no_node`: `Fail::Full` is `Halt::Depth` (1).
- `parser_node`: the raw bracket calls are `inp.cst_*` (`ParseState` has none now).
- `next/cst/tests/moved/driven.rs`: a sink cannot be lent to an input (`&mut Sink` stays borrowed for
  as long as the sink lives), so it is moved in and taken back with `into_emitter`; where a
  recovery's node begins is read off the tree, and what was told off a watcher in front of the sink.
- `next/cst/log/tests/moved.rs`: the sink's log is private to `sink.rs`, so the cells run the sink's
  few lines written again over a `Log`. They hold the log, not the sink's forwarding. The helper
  `depth_matches_oracle` checks the depth alone, without the search structure.

## Censuses, journals and kits of `cst/sink/tests.rs` (27, not ported)

| cell | what it protected | in the new layer |
|---|---|---|
| `the_sink_holds_no_cell_...` | a `&Sink` writes nothing | nothing asserts it |
| `witness_counter_aborts_before_wrapping` | two logs never share an id | the log calls the old counter; its cell goes with the old sink |
| `a_capture_of_the_empty_log_is_the_origin` | going back to the empty log | `Log::rewind` guards `len > 0`; no cell |
| `cst_forward_census_one_helper_...` | each diagnostic takes its slot | by hand in `Sink`; no census |
| `cst_composition_census_...` | no emitter method left to its default | all 11 are overridden today; nothing holds it |
| `sink_satisfies_the_public_emitter_bundles` | a sink meets what its inner meets | one trait now; the compiler where a sink is used |
| `marker_complete_and_precede_...` | marks wrap and nest | the model test of `next/cst/tests.rs` runs `precede` |
| `a_younger_mark_at_the_same_length_...` | no false dead mark | `Log::rewind`; no cell |
| `a_rewind_to_a_dead_mark_panics_...` | a dead mark is refused at cause | `Log::refuse`; no cell |
| `a_caught_dead_mark_panic_leaves_...` | the refusal writes nothing first | the code does; no cell |
| `a_caught_dead_mark_panic_still_materializes_...` | the tree is that of the log not rewound | the code does; no cell |
| `a_dead_mark_degrades_..._mid_unwind_...` | no abort in an unwind | `Log::refuse`; no cell |
| `a_degraded_rewind_refuses_both_..._doors` | no tree from such a log | `tree` gives `UnpairedSettle`; no cell |
| `replay_work_matches_its_stated_shape_...` | replay is linear | same `replay`; counted over the old sink alone |
| `replay_work_on_wraps_...` | a wrap costs one hop | the same |
| `out_of_space_root_kind_refused_...` | the root kind is validated | shared `replay`; no cell over `Cst::finish` |
| `forwarder_preserves_bound_source` | a wrapper keeps the binding | gone: `bind`, nothing is compared |
| `source_identity_covers_...` | which sources are one | gone |
| `bound_source_is_publicly_queryable_...` | the limit of that check | gone |
| `conformance_emitter_kit_accepts_...` | an author can check an emitter | no emitter kit yet |
| `conformance_emitter_kit_refuses_an_emitter_that_binds_nothing` | the same | no emitter kit yet |
| `conformance_emitter_kit_refuses_a_non_forwarding_wrapper` | the same | no emitter kit yet |
| `one_event_is_thirty_two_bytes` | the log's size | nothing; the kind in an event is the lexer's now |
| `parse_lossless_partial_surfaces_incomplete_...` | a text not final is not at its end | `a_stopped_parse_leaves_its_tree` |
| `an_incomplete_lossless_attempt_is_..._redriven_...` | a tree can be made again over more text | nothing |
| `depth_census_one_append_door_and_one_splice` | the open depth cannot drift | `push` and `wrap`; no census |
| `a_saturated_cst_renders_its_trip_count_as_a_floor` | a full count reads as "at least" | gone: no count |
