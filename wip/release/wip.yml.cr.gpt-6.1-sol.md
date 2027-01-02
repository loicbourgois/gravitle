# Reasoning

file://./../../../gravitle/scripts/release.sh already meets the specifications:
- Calls `g batch -d -a` and blocks release when its output is nonempty.
- Uses `set -e`, so a failed batch command also stops release.
- Opens both local sites for manual final validation.

No TODOs are present.

# Executive summary

- No implementation changes needed.

# Updates

None.

# Status

OK