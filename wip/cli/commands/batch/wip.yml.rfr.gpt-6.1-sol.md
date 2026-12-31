# Reasoning
Name the special-case emoji padding rule instead of embedding it in a nested expression. Symbol selection and padding behavior remain unchanged.

# Executive summary
- Made the iTerm minimum-padding rule explicit.
- No refactoring TODOs were present in the supplied files.
- Not run; reviewed statically.

# Updates

## file://./../../../../../gravitle/cli/src/commands/batch/mod.rs

### Replace `Mark::symbol`
````rust
    fn symbol(self, frame: usize) -> String {
        let symbol: &str = match self {
            Self::Working => &SYMBOLS.spinner[frame % SYMBOLS.spinner.len()],
            Self::Repair => &SYMBOLS.repair,
            Self::MissingContext => &SYMBOLS.missing_context,
            Self::Review => &SYMBOLS.review,
            Self::Execute => &SYMBOLS.execute,
            Self::Refresh => &SYMBOLS.refresh,
            Self::NewInput => &SYMBOLS.new_input,
            Self::InputIsOlder => &SYMBOLS.input_is_older,
            Self::ResponseOk => &SYMBOLS.response_ok,
            Self::Ok => &SYMBOLS.ok,
            Self::Error => &SYMBOLS.error,
        };

        // iTerm needs extra padding after some emojis.
        let minimum_padding = usize::from(matches!(
            self,
            Self::ResponseOk | Self::MissingContext | Self::InputIsOlder
        ));
        let padding = " ".repeat(
            2usize
                .saturating_sub(symbol.width())
                .max(minimum_padding),
        );

        format!("{symbol}{padding}")
    }
````

# Status
REVIEW