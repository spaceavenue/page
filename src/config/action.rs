use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Defines a keymap as a slice of `(Action, &[(KeyModifiers, KeyCode)])`.
///
/// Each action lists any number of keys, separated by commas. A key is either a bare code or one or
/// more modifiers joined with `|` followed by `+` and a code.
macro_rules! keymap {
  (@key $c:literal) => { KeyCode::Char($c) };
  (@key $k:ident)   => { KeyCode::$k };

  // Key list muncher: accumulates `(mods, code),` pairs, then emits them as a slice.
  (@keys [$($acc:tt)*]) => { &[$($acc)*] };
  (@keys [$($acc:tt)*] $($m:ident)|+ + $c:tt $(, $($rest:tt)*)?) => {
    keymap!(
      @keys
      [$($acc)* (KeyModifiers::NONE $(.union(KeyModifiers::$m))+, keymap!(@key $c)),]
      $($($rest)*)?
    )
  };
  (@keys [$($acc:tt)*] $c:tt $(, $($rest:tt)*)?) => {
    keymap!(
      @keys
      [$($acc)* (KeyModifiers::NONE, keymap!(@key $c)),]
      $($($rest)*)?
    )
  };

  ($vis:vis $name:ident: $(#[doc = $doc:expr] [$($keys:tt)*] => $action:ident),+ $(,)? ) => {
    /// User-facing actions.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Action { $(#[doc = $doc] $action),+ }

    impl Action {
      /// What this action does.
      #[must_use]
      #[allow(dead_code)]
      pub fn help(self) -> &'static str {
        match self { $(Self::$action => $doc.trim()),+ }
      }
    }

    $vis const $name: &[(Action, &[(KeyModifiers, KeyCode)])] = &[
      $((Action::$action, keymap!(@keys [] $($keys)*))),+
    ];
  };
}

// note: the letter case matters here, becuase 'G' == Shift + G

keymap! {
  pub(super) KEYMAP:
  /// Quit the pager
  [Esc, 'q', CONTROL + 'c'] => Quit,
  /// Scroll up one line
  [Up, 'k'] => LineUp,
  /// Scroll down one line
  [Down, Enter, 'j'] => LineDown,
  /// Scroll up one page
  [PageUp, CONTROL + 'b'] => PageUp,
  /// Scroll down one page
  [PageDown, ' ', CONTROL + 'f'] => PageDown,
  /// Scroll up half a page
  [CONTROL + 'u'] => HalfPageUp,
  /// Scroll down half a page
  [CONTROL + 'd'] => HalfPageDown,
  /// Jump to the top
  [Home, 'g'] => GotoTop,
  /// Jump to the bottom
  [End, 'G'] => GotoBottom,
  /// Scroll left one column (no-wrap mode only)
  [Left] => ScrollLeft,
  /// Scroll right one column (no-wrap mode only)
  [Right] => ScrollRight,
  /// Reset horizontal scroll position (no-wrap mode only)
  ['0'] => ScrollHome,
  /// Toggle follow mode
  ['F'] => FollowToggle,
  /// Toggle resuming / pausing follow mode when scrolling to the bottom
  [ALT + 'f'] => FollowResume,
  /// Start searching
  ['/'] => SearchStart,
  /// Start searching backwards
  ['?'] => SearchStartBack,
  /// Filter and show lines matching pattern only. Empty pattern clears the filter
  ['&'] => Filter,
  /// Jump to the next match
  ['n'] => SearchForward,
  /// Jump to the previous match
  ['N'] => SearchBackward,
  /// Toggle between literal and regex search
  [ALT + 'r'] => SearchModeToggle,
  /// Cycle between smart, match and ignore case
  [ALT + 'c'] => SearchCaseToggle,
  /// Toggle incremental search
  [ALT + 'i'] => IncSearchToggle,
  /// Toggle status bar
  [ALT + 's'] => StatusBarToggle,
  /// Show the help screen
  ['h'] => Help,
}

/// Get the action for this key event.
#[must_use]
pub fn action_for_key(key: KeyEvent) -> Option<Action> {
  if !key.is_press() {
    return None;
  }
  let mods = match key.code {
    // a caveat here is crossterm will send, for eg, Shift+g as Char(G), KeyModifiers::SHIFT. we can
    // just match on capital letters, so remove the Shift modifier.
    KeyCode::Char(_) => key.modifiers - KeyModifiers::SHIFT,
    _ => key.modifiers,
  };

  KEYMAP
    .iter()
    .find(|(_, keys)| keys.contains(&(mods, key.code)))
    .map(|(action, _)| *action)
}
