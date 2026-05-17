# Agent-Rust

> This is a direct rewrite of [agent-c](https://github.com/bravenewxyz/agent-c) in Rust.

A lightweight AI agent written in Rust that communicates with OpenRouter and executes shell commands.

## Features

- **Tool Calling**: OpenAI-compatible `tools` API for shell command execution
- **Streaming**: Tokens print as they arrive via SSE
- **Conversation Memory**: Sliding window of 20 messages with tool call history
- **Error Reporting**: API errors (HTTP status, network failures) printed to stderr

## Quick Start

```bash
export OR_KEY=your_openrouter_api_key
cargo run
```

## Build

```bash
cargo build --release
OR_KEY=your_key ./target/release/agent-rust
```

## How It Works

The agent connects to OpenRouter, sends messages with a `sh` tool definition, and streams the response. When the model returns a `tool_calls` response, the agent executes the command via `sh -c`, sends the result back, and gets a follow-up response. Up to 5 tool calls per turn.

## License

**CC0 — No Rights Reserved**
