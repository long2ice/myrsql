# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

MyRSQL is a high-performance async MySQL driver for Python, powered by Rust. It uses PyO3 for Python bindings and `mysql_async` as the underlying Rust MySQL driver.

## Build Commands

```bash
# Install dependencies
uv sync

# Build the Rust extension (required after Rust code changes)
uv run maturin develop

# Run all tests (requires MySQL running)
uv run pytest

# Run a single test file
uv run pytest tests/test_cursor.py

# Run a single test
uv run pytest tests/test_cursor.py::test_cursor_select

# Format Python code
uv run ruff format .

# Lint Python code
uv run ruff check .

# Type check
uv run ty check
```

## Test Configuration

Tests require a MySQL server. Configure via environment variables:

- `MYSQL_HOST` (default: localhost)
- `MYSQL_PORT` (default: 3306)
- `MYSQL_USER` (default: root)
- `MYSQL_PASSWORD` (default: empty)
- `MYSQL_DATABASE` (default: test)

## Architecture

```
Python API (myrsql) → PyO3 Bindings (_myrsql) → Tokio Runtime → mysql_async → MySQL
```

### Rust Source (`src/`)

| File             | Purpose                                                          |
| ---------------- | ---------------------------------------------------------------- |
| `lib.rs`         | PyO3 module entry point, exports all classes/functions           |
| `connection.rs`  | `connect()` function and `Connection` class                      |
| `cursor.rs`      | `Cursor` (tuple results) and `DictCursor` (dict results) classes |
| `pool.rs`        | `create_pool()` function and `Pool` class                        |
| `transaction.rs` | `Transaction` class with context manager support                 |
| `errors.rs`      | DB-API 2.0 exception hierarchy                                   |
| `types.rs`       | Bidirectional Python ↔ MySQL type conversions                    |

### Python Package (`python/myrsql/`)

| File          | Purpose                              |
| ------------- | ------------------------------------ |
| `__init__.py` | Public API re-exports from `_myrsql` |
| `_myrsql.pyi` | Type stubs for IDE support           |

### Key Implementation Details

- **Placeholder conversion**: Python's `%s` placeholders are converted to `?` for mysql_async in `cursor.rs:convert_placeholders()`
- **Async integration**: Uses `pyo3-async-runtimes` with Tokio to bridge Python asyncio and Rust futures
- **Connection state**: `ConnectionInner` wraps `mysql_async::Conn` with an `autocommit` flag
- **Transaction safety**: `TransactionState` prevents double commit/rollback
