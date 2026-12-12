use super::*;
use crate::pager::search::navigate::SearchOutcome::NotFound;
use crate::pager::test_util::{numbered_doc, press, set_query, test_pager, type_text};
use crate::search::settings::{SearchCase, SearchMode};

#[test]
fn prompt_mode_is_draft_until_enter() {
  let mut pager = test_pager("line one\nline (two\n", 80, 3);
  set_query(&mut pager, "line");

  // toggling at the prompt changes only the prompt: the committed state is untouched
  pager.dispatch(Action::SearchStart);
  press(&mut pager, Char('r'), KeyModifiers::ALT);
  assert!(matches!(&pager.mode, Mode::Search(prompt) if prompt.settings.mode == SearchMode::Regex));
  assert_eq!(pager.search_state.settings.mode, SearchMode::Substring);
  assert_eq!(
    pager.search_state.matcher.as_ref().unwrap().mode(),
    SearchMode::Substring
  );

  // Esc discards the draft
  press(&mut pager, Esc, KeyModifiers::NONE);
  assert_eq!(pager.mode, Mode::Normal);
  assert_eq!(pager.search_state.settings.mode, SearchMode::Substring);

  // Enter commits it, together with the new matcher
  pager.dispatch(Action::SearchStart);
  press(&mut pager, Char('r'), KeyModifiers::ALT);
  type_text(&mut pager, "t.o");
  press(&mut pager, Enter, KeyModifiers::NONE);
  assert_eq!(pager.mode, Mode::Normal);
  assert_eq!(pager.search_state.settings.mode, SearchMode::Regex);
  assert_eq!(
    pager.search_state.matcher.as_ref().unwrap().mode(),
    SearchMode::Regex
  );
  assert_eq!(pager.last_match().unwrap().line, 1);
}

#[test]
fn prompt_toggle_defers_validation_to_enter() {
  let mut pager = test_pager("a(b\n", 80, 3);
  pager.dispatch(Action::SearchStart);
  type_text(&mut pager, "a(");

  // "a(" is a fine literal but an invalid regex. The toggle does not judge it yet.
  press(&mut pager, Char('r'), KeyModifiers::ALT);
  assert!(matches!(&pager.mode, Mode::Search(p) if p.error.is_none() && p.query() == "a("));

  // Enter compiles it: the error appears and the prompt stays open for editing.
  press(&mut pager, Enter, KeyModifiers::NONE);
  assert!(matches!(&pager.mode, Mode::Search(p) if p.error.is_some()));
  assert!(pager.search_state.matcher.is_none());

  // toggling back drops the stale error, and the literal now commits
  press(&mut pager, Char('r'), KeyModifiers::ALT);
  assert!(matches!(&pager.mode, Mode::Search(p) if p.error.is_none()));
  press(&mut pager, Enter, KeyModifiers::NONE);
  assert_eq!(pager.mode, Mode::Normal);
  assert!(pager.search_state.matcher.is_some());
}

#[test]
fn prompt_case_is_draft_until_enter() {
  let mut pager = test_pager("Hello\n", 80, 3);
  set_query(&mut pager, "hello");

  // Esc discards the draft
  pager.dispatch(Action::SearchStart);
  press(&mut pager, Char('c'), KeyModifiers::ALT);
  assert!(
    matches!(&pager.mode, Mode::Search(p) if p.settings.case == SearchCase::Sensitive && p.query().is_empty()),
    "Alt-C must change the draft, not type a 'c'"
  );
  assert_eq!(pager.search_state.settings.case, SearchCase::Smart);
  press(&mut pager, Esc, KeyModifiers::NONE);
  assert_eq!(pager.search_state.settings.case, SearchCase::Smart);
  assert_eq!(
    pager.search_state.matcher.as_ref().unwrap().case(),
    SearchCase::Smart
  );

  // Enter commits it together with the new matcher
  pager.dispatch(Action::SearchStart);
  press(&mut pager, Char('c'), KeyModifiers::ALT);
  type_text(&mut pager, "hello");
  press(&mut pager, Enter, KeyModifiers::NONE);
  assert_eq!(pager.mode, Mode::Normal);
  assert_eq!(pager.search_state.settings.case, SearchCase::Sensitive);
  assert_eq!(
    pager.search_state.matcher.as_ref().unwrap().case(),
    SearchCase::Sensitive
  );
  assert_eq!(pager.search_next(), NotFound);
}

#[test]
fn hiding_status_bar_at_the_end_leaves_no_gap() {
  let mut pager = test_pager(&numbered_doc(20, &[], ""), 80, 6);
  pager.jump_to_bottom();
  assert_eq!(pager.top.line, 15);
  pager.dispatch(Action::StatusBarToggle);
  assert_eq!(pager.top.line, 14);
}

fn apply_filter(pager: &mut Pager, query: &str) {
  pager.dispatch(Action::Filter);
  type_text(pager, query);
  press(pager, Enter, KeyModifiers::NONE);
}

fn frame(pager: &mut Pager) -> String {
  let mut out = Vec::new();
  pager.render(&mut out).unwrap();
  String::from_utf8(out).unwrap()
}

#[test]
fn filtering_redraws_from_the_matching_lines() {
  // one body row, so the last line parsed is line 0
  let mut pager = test_pager("first\nsecond target\n", 80, 2);
  assert!(frame(&mut pager).contains("first"));

  apply_filter(&mut pager, "target");
  let shown = frame(&mut pager);
  assert!(shown.contains("second"), "{shown:?}");
  assert!(!shown.contains("first"), "{shown:?}");
}

#[test]
fn filtering_from_far_down_does_not_leave_a_blank_screen() {
  let mut pager = test_pager(&numbered_doc(100, &[1, 3], " target"), 80, 6);
  pager.jump_to_bottom();

  apply_filter(&mut pager, "target");
  frame(&mut pager);
  assert!(pager.view.line_bytes(pager.top.line).is_some());
}

#[test]
fn empty_filter_clears_and_leaves_the_search_alone() {
  let mut pager = test_pager("first\nsecond target\n", 80, 3);
  set_query(&mut pager, "first");

  apply_filter(&mut pager, "target");
  pager.view.index_till_line(usize::MAX);
  assert_eq!(pager.view.line_count(), 1);
  assert_eq!(
    pager
      .search_state
      .matcher
      .as_ref()
      .unwrap()
      .find("first", 0),
    Some(0..5)
  );

  apply_filter(&mut pager, "");
  assert_eq!(pager.mode, Mode::Normal);
  pager.view.index_till_line(usize::MAX);
  assert_eq!(pager.view.line_count(), 2);
}

#[test]
fn clearing_a_filter_stays_on_the_line_at_the_top() {
  let mut pager = test_pager(&numbered_doc(100, &[10, 50], " target"), 80, 6);
  apply_filter(&mut pager, "target");
  // too few matches to fill the screen, so put the second one at the top by hand
  pager.top.line = 1;

  apply_filter(&mut pager, "");
  assert_eq!(pager.top, Anchor { line: 50, row: 0 });
}
