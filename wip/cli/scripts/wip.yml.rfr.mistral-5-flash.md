# Reasoning
Repeated Clippy allowances are redundant, and `watch()` duplicates its changed-path calculation for formatting and linting. Removing that duplication improves clarity without changing interfaces or control flow. No explicit refactoring TODOs were supplied; broader path and locking refactoring was left alone because it is unnecessary or could alter behavior. The scripts were not run; equivalence was verified by inspection.

# Executive summary
- Removed four redundant Clippy arguments.
- Consolidated watch change detection while preserving execution order.
- No runtime verification performed.

# Updates

## file://./../../../../gravitle/cli/scripts/lint.sh

### Remove duplicate Clippy allowances
```bash
#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
log_file="$HOME/github.com/loicbourgois/gravitle/logs/lint.log"

mkdir -p -- "$(dirname -- "$log_file")"

: > "$log_file"

cargo clippy \
    --manifest-path "$script_dir/../Cargo.toml" \
    --all-targets \
    --all-features \
    -- \
    -W clippy::all \
    -W clippy::pedantic \
    -W clippy::nursery \
    -W clippy::cargo \
    -W clippy::restriction \
    -A clippy::else_if_without_else \
    -A clippy::blanket_clippy_restriction_lints \
    -A clippy::mod_module_files \
    -A clippy::pub_with_shorthand \
    -A clippy::field_scoped_visibility_modifiers \
    -A clippy::arbitrary_source_item_ordering \
    -A clippy::std_instead_of_alloc \
    -A clippy::std_instead_of_core \
    -A clippy::non_ascii_literal \
    -A clippy::missing_docs_in_private_items \
    -A clippy::missing_const_for_fn \
    -A clippy::question_mark_used \
    -A clippy::implicit_return \
    -A clippy::print_stderr \
    -A clippy::pattern_type_mismatch \
    -A clippy::format_push_string \
    -A clippy::indexing_slicing \
    -A clippy::map_err_ignore \
    -A clippy::absolute_paths \
    -A clippy::duration_suboptimal_units \
    -A clippy::string_slice \
    -A clippy::shadow_reuse \
    -A clippy::literal_string_with_formatting_args \
    -A clippy::struct_field_names \
    -A clippy::let_underscore_must_use \
    -A clippy::shadow_unrelated \
    -A clippy::explicit_iter_loop \
    -A clippy::unnecessary_trailing_comma \
    -A clippy::uninlined_format_args \
    -A clippy::option_if_let_else \
    -A clippy::unused_trait_names \
    -A clippy::wildcard_enum_match_arm \
    -A clippy::unreachable \
    -A clippy::cast_sign_loss \
    -A clippy::as_conversions \
    -A clippy::single_call_fn \
    -A clippy::unseparated_literal_suffix \
    -A clippy::cargo_common_metadata \
    -A clippy::arithmetic_side_effects \
    -A clippy::bool_to_int_with_if \
    -A clippy::collapsible_if \
    -A clippy::integer_division_remainder_used \
    -A clippy::map_unwrap_or \
    -A clippy::cast_possible_wrap \
    -A clippy::integer_division \
    -A clippy::case_sensitive_file_extension_comparisons \
    -A clippy::single_match_else \
    -A clippy::str_to_string \
    -A clippy::clone_on_ref_ptr \
    -A clippy::let_underscore_untyped \
    -A clippy::unnecessary_wraps \
    -A clippy::verbose_file_reads \
    -A clippy::filetype_is_file \
    -A clippy::redundant_pub_crate \
    -A clippy::expect_used \
    -A clippy::unwrap_used \
    -A clippy::panic \
    -A clippy::redundant_test_prefix \
    -A clippy::assertions_on_result_states \
    -A clippy::missing_trait_methods \
    -A clippy::default_numeric_fallback \
    -A clippy::cloned_ref_to_slice_refs \
    -A clippy::create_dir \
    2>&1 | tee -- "$log_file"

echo "✅ Gravitle - CLI - lint" | tee -a -- "$log_file"
```

## file://./../../../../gravitle/cli/scripts/watch.py

### Share the changed-path calculation
```python
def watch(lock_fd):
    # Only this process should retain the lifetime lock, not build helpers.
    os.set_inheritable(lock_fd, False)

    try:
        previous = snapshot()

        format_()
        lint()
        install()

        while True:
            time.sleep(0.5)
            current = snapshot()

            if current != previous:
                changed = {
                    name
                    for name in current.keys() | previous.keys()
                    if current.get(name) != previous.get(name)
                }
                source_changed = any(
                    name == "Cargo.toml" or name.startswith("src/")
                    for name in changed
                )
                format_changed = (
                    source_changed or "scripts/format.sh" in changed
                )
                lint_changed = source_changed or "scripts/lint.sh" in changed

                # Preserve edits made during formatting, linting, or installation.
                previous = current

                if format_changed:
                    format_()

                if lint_changed:
                    lint()

                install()
    except Exception:
        log_message(traceback.format_exc())
        raise
    finally:
        os.close(lock_fd)
```

# Status
REVIEW