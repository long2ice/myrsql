"""
MyRSQL - High-performance async MySQL driver for Python

A fast asyncio MySQL driver powered by Rust.
"""

from myrsql._myrsql import (
    # Functions
    connect,
    create_pool,
    # Classes
    Connection,
    Cursor,
    DictCursor,
    Pool,
    Transaction,
    # Exceptions
    DatabaseError,
    DataError,
    Error,
    IntegrityError,
    InterfaceError,
    InternalError,
    NotSupportedError,
    OperationalError,
    ProgrammingError,
)

__version__ = "0.1.0"
__all__ = [
    # Functions
    "connect",
    "create_pool",
    # Classes
    "Connection",
    "Pool",
    "Cursor",
    "DictCursor",
    "Transaction",
    # Exceptions
    "Error",
    "DatabaseError",
    "InterfaceError",
    "OperationalError",
    "ProgrammingError",
    "IntegrityError",
    "DataError",
    "NotSupportedError",
    "InternalError",
]
