# Formatting, clippy and every test
check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo clippy --all-targets --features serde -- -D warnings
    cargo test --workspace
    cargo test --features serde --test theme
    cargo clippy --all-targets --features driver -- -D warnings
    cargo test --features driver --lib driver
    cargo clippy --all-targets --features driver,rich-answers -- -D warnings
    cargo test --features rich-answers --lib agent
    just check-terminal

# The vendored gpui-base's own tests of the patch. Slow the first time: it builds the kit's test dependencies.
check-vendor:
    cd vendor/gpui-base && CARGO_TARGET_DIR=../../target/vendor cargo test --lib --features test-support -- caret_unless_it_asks patched_options_start_off replacement

# The terminal: Typecase's scripted one and the vendored gpui-cn one. Needs Zig 0.17 on the PATH.
check-terminal:
    cargo clippy --all-targets --features terminal -- -D warnings
    cargo test --features terminal --lib terminal
    cd vendor/gpui-cn-terminal && CARGO_TARGET_DIR=../../target cargo test

# The demo, a dashboard of the charts with made-up data, as a Mac app
demo:
    cargo run -p typecase-demo

