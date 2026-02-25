"""Type stubs for myrsql._myrsql Rust extension"""

from collections.abc import Awaitable, Sequence
from datetime import date, datetime, time, timedelta
from decimal import Decimal
from typing import Any, Literal, Optional, Union, overload

# Type aliases
_ParamValue = Union[None, bool, int, float, str, bytes, date, datetime, time, timedelta, Decimal]
_Params = Optional[Sequence[_ParamValue]]
_Row = tuple[Any, ...]
_DictRow = dict[str, Any]

# Exceptions (DB-API 2.0 compliant hierarchy)

class Error(Exception):
    """Base exception for all myrsql errors"""

    ...

class DatabaseError(Error):
    """Exception for database-related errors"""

    ...

class InterfaceError(Error):
    """Exception for interface-related errors"""

    ...

class OperationalError(DatabaseError):
    """Exception for operational errors (connection issues, etc.)"""

    ...

class ProgrammingError(DatabaseError):
    """Exception for programming errors (SQL syntax, etc.)"""

    ...

class IntegrityError(DatabaseError):
    """Exception for integrity constraint violations"""

    ...

class DataError(DatabaseError):
    """Exception for data-related errors"""

    ...

class NotSupportedError(DatabaseError):
    """Exception for unsupported operations"""

    ...

class InternalError(DatabaseError):
    """Exception for internal database errors"""

    ...

# Connection

class Connection:
    """MySQL database connection"""

    @property
    def closed(self) -> bool:
        """Whether the connection is closed"""
        ...

    @property
    def autocommit(self) -> bool:
        """Autocommit mode status"""
        ...

    @overload
    def cursor(self, cursor_class: None = None) -> "Cursor":
        """Create a cursor returning tuples"""
        ...

    @overload
    def cursor(self, cursor_class: Literal["DictCursor", "dict"]) -> "DictCursor":
        """Create a cursor returning dictionaries"""
        ...

    def cursor(self, cursor_class: Optional[str] = None) -> Union["Cursor", "DictCursor"]:
        """Create a cursor for executing queries"""
        ...

    def begin(self) -> Awaitable[None]:
        """Begin a transaction"""
        ...

    def commit(self) -> Awaitable[None]:
        """Commit the current transaction"""
        ...

    def rollback(self) -> Awaitable[None]:
        """Rollback the current transaction"""
        ...

    def close(self) -> Awaitable[None]:
        """Close the connection"""
        ...

    def ping(self) -> Awaitable[None]:
        """Ping the server to check connection"""
        ...

    async def __aenter__(self) -> "Connection": ...
    async def __aexit__(
        self,
        exc_type: Optional[type[BaseException]],
        exc_val: Optional[BaseException],
        exc_tb: Optional[Any],
    ) -> None: ...

# Pool

class Pool:
    """MySQL connection pool"""

    @property
    def minsize(self) -> int:
        """Minimum number of connections in the pool"""
        ...

    @property
    def maxsize(self) -> int:
        """Maximum number of connections in the pool"""
        ...

    @property
    def size(self) -> int:
        """Current number of connections in the pool"""
        ...

    @property
    def freesize(self) -> int:
        """Number of free connections in the pool"""
        ...

    def acquire(self) -> Awaitable[Connection]:
        """Acquire a connection from the pool"""
        ...

    def close(self) -> Awaitable[None]:
        """Close the pool and all connections"""
        ...

    async def __aenter__(self) -> "Pool": ...
    async def __aexit__(
        self,
        exc_type: Optional[type[BaseException]],
        exc_val: Optional[BaseException],
        exc_tb: Optional[Any],
    ) -> None: ...

# Cursor

class Cursor:
    """Cursor for executing queries (returns tuples)"""

    @property
    def rowcount(self) -> int:
        """Number of rows affected by the last operation"""
        ...

    @property
    def lastrowid(self) -> Optional[int]:
        """Row ID of the last inserted row"""
        ...

    @property
    def arraysize(self) -> int:
        """Number of rows to fetch with fetchmany()"""
        ...

    @arraysize.setter
    def arraysize(self, value: int) -> None: ...

    @property
    def description(self) -> Optional[Sequence[tuple[str, int, None, None, None, None, None]]]:
        """Column descriptions (DB-API 2.0 format)"""
        ...

    def execute(
        self,
        query: str,
        args: _Params = None,
    ) -> Awaitable[None]:
        """Execute a query"""
        ...

    def executemany(
        self,
        query: str,
        args_list: Sequence[Sequence[_ParamValue]],
    ) -> Awaitable[None]:
        """Execute a query with multiple parameter sets"""
        ...

    def fetchone(self) -> Optional[_Row]:
        """Fetch the next row"""
        ...

    def fetchmany(self, size: Optional[int] = None) -> list[_Row]:
        """Fetch multiple rows"""
        ...

    def fetchall(self) -> list[_Row]:
        """Fetch all remaining rows"""
        ...

    def close(self) -> None:
        """Close the cursor"""
        ...

    def __iter__(self) -> "Cursor": ...
    def __next__(self) -> _Row: ...
    async def __aenter__(self) -> "Cursor": ...
    async def __aexit__(
        self,
        exc_type: Optional[type[BaseException]],
        exc_val: Optional[BaseException],
        exc_tb: Optional[Any],
    ) -> bool: ...

# DictCursor

class DictCursor:
    """Cursor for executing queries (returns dictionaries)"""

    @property
    def rowcount(self) -> int:
        """Number of rows affected by the last operation"""
        ...

    @property
    def lastrowid(self) -> Optional[int]:
        """Row ID of the last inserted row"""
        ...

    @property
    def arraysize(self) -> int:
        """Number of rows to fetch with fetchmany()"""
        ...

    @arraysize.setter
    def arraysize(self, value: int) -> None: ...

    @property
    def description(self) -> Optional[Sequence[tuple[str, int, None, None, None, None, None]]]:
        """Column descriptions (DB-API 2.0 format)"""
        ...

    def execute(
        self,
        query: str,
        args: _Params = None,
    ) -> Awaitable[None]:
        """Execute a query"""
        ...

    def executemany(
        self,
        query: str,
        args_list: Sequence[Sequence[_ParamValue]],
    ) -> Awaitable[None]:
        """Execute a query with multiple parameter sets"""
        ...

    def fetchone(self) -> Optional[_DictRow]:
        """Fetch the next row as a dictionary"""
        ...

    def fetchmany(self, size: Optional[int] = None) -> list[_DictRow]:
        """Fetch multiple rows as dictionaries"""
        ...

    def fetchall(self) -> list[_DictRow]:
        """Fetch all remaining rows as dictionaries"""
        ...

    def close(self) -> None:
        """Close the cursor"""
        ...

    def __iter__(self) -> "DictCursor": ...
    def __next__(self) -> _DictRow: ...
    async def __aenter__(self) -> "DictCursor": ...
    async def __aexit__(
        self,
        exc_type: Optional[type[BaseException]],
        exc_val: Optional[BaseException],
        exc_tb: Optional[Any],
    ) -> bool: ...

# Transaction

class Transaction:
    """Transaction context manager"""

    @overload
    def cursor(self, cursor_class: None = None) -> Cursor:
        """Create a cursor returning tuples"""
        ...

    @overload
    def cursor(self, cursor_class: Literal["DictCursor", "dict"]) -> DictCursor:
        """Create a cursor returning dictionaries"""
        ...

    def cursor(self, cursor_class: Optional[str] = None) -> Union[Cursor, DictCursor]:
        """Create a cursor within the transaction"""
        ...

    def commit(self) -> Awaitable[None]:
        """Commit the transaction"""
        ...

    def rollback(self) -> Awaitable[None]:
        """Rollback the transaction"""
        ...

    async def __aenter__(self) -> "Transaction": ...
    async def __aexit__(
        self,
        exc_type: Optional[type[BaseException]],
        exc_val: Optional[BaseException],
        exc_tb: Optional[Any],
    ) -> bool: ...

# Factory Functions

def connect(
    user: Optional[str] = None,
    password: Optional[str] = None,
    host: Optional[str] = None,
    database: Optional[str] = None,
    unix_socket: Optional[str] = None,
    port: int = 0,
    charset: Optional[str] = None,
    sql_mode: Optional[str] = None,
    read_default_file: Any = None,
    conv: Any = None,
    use_unicode: bool = True,
    client_flag: int = 0,
    cursor_cls: Any = None,
    init_command: Optional[str] = None,
    connect_timeout: Optional[int] = None,
    read_default_group: Optional[str] = None,
    autocommit: bool = False,
    local_infile: bool = False,
    max_allowed_packet: Optional[int] = None,
    auth_plugin_map: Any = None,
    read_timeout: Optional[float] = None,
    binary_prefix: bool = False,
    program_name: Optional[str] = None,
    echo: bool = False,
    server_public_key: Any = None,
    ssl: Any = None,
    db: Optional[str] = None,
) -> Awaitable[Connection]:
    """
    Create a connection to a MySQL server.

    Parameters mirror asyncmy's ``connect()`` for drop-in compatibility.
    ``host`` defaults to ``127.0.0.1`` and ``port`` defaults to ``3306`` when
    their values are ``None`` / ``0`` respectively.
    ``db`` is an alias for ``database``; ``database`` takes precedence.
    ``connect_timeout`` defaults to 10 seconds (same as asyncmy).

    Parameters that are accepted for API compatibility but currently ignored:
    ``conv``, ``use_unicode``, ``client_flag``, ``cursor_cls``,
    ``read_default_file``, ``read_default_group``, ``local_infile``,
    ``max_allowed_packet``, ``auth_plugin_map``, ``read_timeout``,
    ``binary_prefix``, ``program_name``, ``echo``, ``server_public_key``,
    ``ssl``.
    """
    ...

def create_pool(
    minsize: int = 1,
    maxsize: int = 10,
    echo: bool = False,
    pool_recycle: int = 3600,
    user: Optional[str] = None,
    password: Optional[str] = None,
    host: Optional[str] = None,
    database: Optional[str] = None,
    unix_socket: Optional[str] = None,
    port: int = 0,
    charset: Optional[str] = None,
    sql_mode: Optional[str] = None,
    read_default_file: Any = None,
    conv: Any = None,
    use_unicode: bool = True,
    client_flag: int = 0,
    cursor_cls: Any = None,
    init_command: Optional[str] = None,
    connect_timeout: Optional[int] = None,
    read_default_group: Optional[str] = None,
    autocommit: bool = False,
    local_infile: bool = False,
    max_allowed_packet: Optional[int] = None,
    auth_plugin_map: Any = None,
    read_timeout: Optional[float] = None,
    binary_prefix: bool = False,
    program_name: Optional[str] = None,
    server_public_key: Any = None,
    ssl: Any = None,
    db: Optional[str] = None,
) -> Awaitable[Pool]:
    """
    Create a MySQL connection pool.

    Pool-specific parameters:
    - ``minsize`` / ``maxsize``: pool size bounds (default 1 / 10).
    - ``pool_recycle``: max connection lifetime in seconds (default 3600);
      set to ``-1`` to disable recycling.
    - ``echo``: accepted for asyncmy compatibility (currently ignored).

    All other parameters are forwarded to the underlying connection and are
    identical to those of ``connect()``.
    """
    ...
