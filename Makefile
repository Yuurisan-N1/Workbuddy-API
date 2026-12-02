.PHONY: all build run release start check fmt clean size

all: build

build:
	cargo build --release

run:
	cargo run --release -- run

release:
	cargo build --release

start:
	./target/release/workbuddybridge-bot run

check:
	cargo clippy -- -D warnings

fmt:
	cargo fmt

clean:
	cargo clean

size:
	ls -lh target/release/workbuddybridge-bot
