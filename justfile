# Formatting, clippy and every test
check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo clippy --all-targets --features serde -- -D warnings
    cargo test --workspace
    cargo test --features serde --test theme

# The vendored gpui-base's own tests of the patch. Slow the first time: it builds the kit's test dependencies.
check-vendor:
    cd vendor/gpui-base && CARGO_TARGET_DIR=../../target/vendor cargo test --lib --features test-support -- caret_unless_it_asks patched_options_start_off replacement
