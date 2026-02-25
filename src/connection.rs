//! MySQL Connection wrapper

use crate::cursor::{Cursor, DictCursor};
use crate::errors::FastMySQLError;
use mysql_async::prelude::*;
use mysql_async::{Conn, Opts, OptsBuilder};
use pyo3::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

// Default values that match asyncmy's connect() defaults.
const DEFAULT_HOST: &str = "127.0.0.1";
const DEFAULT_PORT: u16 = 3306;
const DEFAULT_CONNECT_TIMEOUT_SECS: u64 = 10;

/// Inner connection state
pub struct ConnectionInner {
    pub conn: Option<Conn>,
    pub autocommit: bool,
}

/// Python-facing Connection class
#[pyclass]
pub struct Connection {
    pub(crate) inner: Arc<Mutex<ConnectionInner>>,
    pub(crate) closed: Arc<AtomicBool>,
}

impl Connection {
    pub fn new(conn: Conn, autocommit: bool) -> Self {
        Connection {
            inner: Arc::new(Mutex::new(ConnectionInner {
                conn: Some(conn),
                autocommit,
            })),
            closed: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn from_pooled(conn: Conn, autocommit: bool) -> Self {
        Self::new(conn, autocommit)
    }
}

#[pymethods]
impl Connection {
    /// Create a cursor for executing queries
    #[pyo3(signature = (cursor_class = None))]
    fn cursor(&self, cursor_class: Option<&str>) -> PyResult<PyObject> {
        Python::with_gil(|py| match cursor_class {
            Some("DictCursor") | Some("dict") => {
                let cursor = DictCursor::new(Arc::clone(&self.inner));
                Ok(cursor.into_pyobject(py)?.into_any().unbind())
            }
            _ => {
                let cursor = Cursor::new(Arc::clone(&self.inner));
                Ok(cursor.into_pyobject(py)?.into_any().unbind())
            }
        })
    }

    /// Begin a transaction
    fn begin<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let inner = Arc::clone(&self.inner);
        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let mut guard = inner.lock().await;
            let conn = guard
                .conn
                .as_mut()
                .ok_or_else(|| FastMySQLError::Connection("Connection is closed".to_string()))?;
            conn.query_drop("BEGIN")
                .await
                .map_err(FastMySQLError::from)?;
            Ok(())
        })
    }

    /// Commit the current transaction
    fn commit<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let inner = Arc::clone(&self.inner);
        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let mut guard = inner.lock().await;
            let conn = guard
                .conn
                .as_mut()
                .ok_or_else(|| FastMySQLError::Connection("Connection is closed".to_string()))?;
            conn.query_drop("COMMIT")
                .await
                .map_err(FastMySQLError::from)?;
            Ok(())
        })
    }

    /// Rollback the current transaction
    fn rollback<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let inner = Arc::clone(&self.inner);
        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let mut guard = inner.lock().await;
            let conn = guard
                .conn
                .as_mut()
                .ok_or_else(|| FastMySQLError::Connection("Connection is closed".to_string()))?;
            conn.query_drop("ROLLBACK")
                .await
                .map_err(FastMySQLError::from)?;
            Ok(())
        })
    }

    /// Close the connection.
    ///
    /// Fast path: if the Tokio mutex is immediately available (the common case after a
    /// cursor finishes), the connection is dropped synchronously and we return an
    /// already-resolved asyncio Future — no cross-thread Tokio dispatch needed.
    ///
    /// Slow path: the mutex is contested (a cursor is mid-execute), fall back to the
    /// usual async Tokio path.
    fn close<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        if let Ok(mut guard) = self.inner.try_lock() {
            let conn = guard.conn.take();
            drop(guard); // release the lock before dropping conn
            drop(conn); // pool return via non-blocking channel send — safe outside Tokio
            self.closed.store(true, Ordering::SeqCst);

            // Return an already-resolved asyncio.Future so `await conn.close()` works
            // without scheduling any Tokio work.
            let asyncio = py.import("asyncio")?;
            if let Ok(loop_) = asyncio.call_method0("get_running_loop") {
                let future = loop_.call_method0("create_future")?;
                future.call_method1("set_result", (py.None(),))?;
                return Ok(future.into_any());
            }
        }

        // Slow path: mutex is contested; close asynchronously via Tokio.
        let inner = Arc::clone(&self.inner);
        let closed_flag = Arc::clone(&self.closed);
        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let mut guard = inner.lock().await;
            let conn = guard.conn.take();
            drop(guard);
            drop(conn);
            closed_flag.store(true, Ordering::SeqCst);
            Ok(())
        })
    }

    /// Ping the server to check connection
    fn ping<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let inner = Arc::clone(&self.inner);
        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let mut guard = inner.lock().await;
            let conn = guard
                .conn
                .as_mut()
                .ok_or_else(|| FastMySQLError::Connection("Connection is closed".to_string()))?;
            conn.ping().await.map_err(FastMySQLError::from)?;
            Ok(())
        })
    }

    /// Check if connection is closed
    #[getter]
    fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Get autocommit status
    #[getter]
    fn autocommit<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let inner = Arc::clone(&self.inner);
        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let guard = inner.lock().await;
            Ok(guard.autocommit)
        })
    }

    /// Async context manager: __aenter__
    fn __aenter__<'py>(slf: PyRef<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        let py = slf.py();
        let slf_obj: PyObject = slf.into_py(py);
        pyo3_async_runtimes::tokio::future_into_py(py, async move { Ok(slf_obj) })
    }

    /// Async context manager: __aexit__
    fn __aexit__<'py>(
        &self,
        py: Python<'py>,
        _exc_type: Option<PyObject>,
        _exc_val: Option<PyObject>,
        _exc_tb: Option<PyObject>,
    ) -> PyResult<Bound<'py, PyAny>> {
        self.close(py)
    }
}

/// Shared connection parameters used by both `connect()` and `create_pool()`.
pub struct ConnectParams<'a> {
    pub host: Option<&'a str>,
    pub port: u16,
    pub user: Option<&'a str>,
    pub password: Option<&'a str>,
    pub database: Option<&'a str>,
    pub unix_socket: Option<&'a str>,
    pub charset: Option<&'a str>,
    pub sql_mode: Option<&'a str>,
    pub init_command: Option<&'a str>,
    /// Connection timeout in seconds. Applied via tokio::time::timeout at the call site.
    pub connect_timeout: Option<u64>,
    pub autocommit: bool,
}

/// Build mysql_async `Opts` from the shared connection parameters.
/// Exported so `pool.rs` can reuse it.
pub fn build_connection_opts(p: &ConnectParams<'_>) -> Opts {
    let host = p.host.filter(|s| !s.is_empty()).unwrap_or(DEFAULT_HOST);
    let port = if p.port == 0 { DEFAULT_PORT } else { p.port };

    // Build init queries executed immediately after every new connection.
    // MySQL's server-side default is autocommit=1, so skip the SET when autocommit is true
    // to avoid an unnecessary extra round-trip on every connect.
    let mut init_queries: Vec<String> = Vec::new();
    if !p.autocommit {
        init_queries.push("SET autocommit=0".to_string());
    }
    if let Some(mode) = p.sql_mode.filter(|s| !s.is_empty()) {
        init_queries.push(format!("SET sql_mode = '{}'", mode));
    }
    if let Some(cmd) = p.init_command.filter(|s| !s.is_empty()) {
        init_queries.push(cmd.to_string());
    }

    let mut builder = OptsBuilder::from_opts(Opts::default())
        .ip_or_hostname(host)
        .tcp_port(port)
        // Larger prepared-statement cache reduces PREPARE round-trips
        .stmt_cache_size(200)
        // Disable Nagle's algorithm so small packets are sent immediately
        .tcp_nodelay(true)
        .init(init_queries);

    // Unix socket takes priority over TCP when provided
    if let Some(sock) = p.unix_socket.filter(|s| !s.is_empty()) {
        builder = builder.socket(Some(sock));
    }

    if let Some(u) = p.user {
        builder = builder.user(Some(u));
    }
    let pass = p.password.unwrap_or("");
    if !pass.is_empty() {
        builder = builder.pass(Some(pass));
    }
    if let Some(db) = p.database.filter(|s| !s.is_empty()) {
        builder = builder.db_name(Some(db));
    }

    builder.into()
}

/// Create a MySQL connection.  Parameter names and defaults match asyncmy's `connect()`.
#[pyfunction]
#[pyo3(signature = (
    user = None,
    password = None,
    host = None,
    database = None,
    unix_socket = None,
    port = 0,
    charset = None,
    sql_mode = None,
    read_default_file = None,
    conv = None,
    use_unicode = true,
    client_flag = 0,
    cursor_cls = None,
    init_command = None,
    connect_timeout = None,
    read_default_group = None,
    autocommit = false,
    local_infile = false,
    max_allowed_packet = None,
    auth_plugin_map = None,
    read_timeout = None,
    binary_prefix = false,
    program_name = None,
    echo = false,
    server_public_key = None,
    ssl = None,
    db = None,
))]
#[allow(unused_variables)]
pub fn connect<'py>(
    py: Python<'py>,
    user: Option<&str>,
    password: Option<&str>,
    host: Option<&str>,
    // `database` is the primary kwarg; `db` is the asyncmy-style alias
    database: Option<&str>,
    unix_socket: Option<&str>,
    port: u16,
    charset: Option<&str>,
    sql_mode: Option<&str>,
    read_default_file: Option<Bound<'py, PyAny>>,
    conv: Option<Bound<'py, PyAny>>,
    use_unicode: bool,
    client_flag: i64,
    cursor_cls: Option<Bound<'py, PyAny>>,
    init_command: Option<&str>,
    connect_timeout: Option<u64>,
    read_default_group: Option<&str>,
    autocommit: bool,
    local_infile: bool,
    max_allowed_packet: Option<u64>,
    auth_plugin_map: Option<Bound<'py, PyAny>>,
    read_timeout: Option<f64>,
    binary_prefix: bool,
    program_name: Option<&str>,
    echo: bool,
    server_public_key: Option<Bound<'py, PyAny>>,
    ssl: Option<Bound<'py, PyAny>>,
    db: Option<&str>,
) -> PyResult<Bound<'py, PyAny>> {
    // `db` is the asyncmy-compatible alias; `database` takes precedence when both are given
    let effective_database = database.or(db);
    let timeout_secs = connect_timeout.unwrap_or(DEFAULT_CONNECT_TIMEOUT_SECS);

    let opts = build_connection_opts(&ConnectParams {
        host,
        port,
        user,
        password,
        database: effective_database,
        unix_socket,
        charset,
        sql_mode,
        init_command,
        connect_timeout,
        autocommit,
    });
    let autocommit_val = autocommit;

    pyo3_async_runtimes::tokio::future_into_py(py, async move {
        let conn_future = Conn::new(opts);
        let conn = if timeout_secs > 0 {
            tokio::time::timeout(Duration::from_secs(timeout_secs), conn_future)
                .await
                .map_err(|_| {
                    FastMySQLError::Connection(format!(
                        "Connection timed out after {} seconds",
                        timeout_secs
                    ))
                })?
                .map_err(FastMySQLError::from)?
        } else {
            conn_future.await.map_err(FastMySQLError::from)?
        };
        Ok(Connection::new(conn, autocommit_val))
    })
}
