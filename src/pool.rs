//! MySQL Connection Pool wrapper

use crate::connection::{build_connection_opts, ConnectParams, Connection};
use crate::errors::FastMySQLError;
use mysql_async::{OptsBuilder, Pool as MysqlPool, PoolConstraints, PoolOpts};
use std::time::Duration;
use pyo3::prelude::*;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Python-facing Pool class
#[pyclass]
pub struct Pool {
    inner: Arc<Mutex<Option<MysqlPool>>>,
    minsize: u32,
    maxsize: u32,
    autocommit: bool,
}

#[pymethods]
impl Pool {
    /// Acquire a connection from the pool
    fn acquire<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let pool = Arc::clone(&self.inner);
        let autocommit = self.autocommit;

        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let guard = pool.lock().await;
            let pool_ref = guard
                .as_ref()
                .ok_or_else(|| FastMySQLError::Pool("Pool is closed".to_string()))?;
            let conn = pool_ref.get_conn().await.map_err(FastMySQLError::from)?;
            Ok(Connection::from_pooled(conn, autocommit))
        })
    }

    /// Close the pool and all connections
    fn close<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let pool = Arc::clone(&self.inner);
        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let mut guard = pool.lock().await;
            if let Some(p) = guard.take() {
                p.disconnect().await.map_err(FastMySQLError::from)?;
            }
            Ok(())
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

    /// Get minimum pool size
    #[getter]
    fn minsize(&self) -> u32 {
        self.minsize
    }

    /// Get maximum pool size
    #[getter]
    fn maxsize(&self) -> u32 {
        self.maxsize
    }

    /// Get current pool size (approximate)
    #[getter]
    fn size(&self) -> usize {
        // mysql_async doesn't expose exact pool statistics
        // Return maxsize as an approximation
        self.maxsize as usize
    }

    /// Get number of free connections (approximate)
    #[getter]
    fn freesize(&self) -> usize {
        // mysql_async doesn't expose this
        0
    }
}

/// Create a MySQL connection pool.
///
/// Accepts the same connection parameters as `connect()` plus pool-specific options.
/// Parameter names and defaults match asyncmy's `create_pool()`.
#[pyfunction]
#[pyo3(signature = (
    minsize = 1,
    maxsize = 10,
    echo = false,
    pool_recycle = 3600,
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
    server_public_key = None,
    ssl = None,
    db = None,
))]
#[allow(unused_variables)]
pub fn create_pool<'py>(
    py: Python<'py>,
    minsize: u32,
    maxsize: u32,
    echo: bool,
    pool_recycle: i64,
    user: Option<&str>,
    password: Option<&str>,
    host: Option<&str>,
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
    server_public_key: Option<Bound<'py, PyAny>>,
    ssl: Option<Bound<'py, PyAny>>,
    db: Option<&str>,
) -> PyResult<Bound<'py, PyAny>> {
    let effective_database = database.or(db);

    let base_opts = build_connection_opts(&ConnectParams {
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

    let mut pool_opts = PoolOpts::new()
        .with_constraints(PoolConstraints::new(minsize as usize, maxsize as usize).unwrap());

    // pool_recycle < 0 means disabled; use absolute TTL to recycle connections
    if pool_recycle > 0 {
        pool_opts = pool_opts.with_abs_conn_ttl(Some(Duration::from_secs(pool_recycle as u64)));
    }

    let opts: mysql_async::Opts = OptsBuilder::from_opts(base_opts)
        .pool_opts(pool_opts)
        .into();

    let minsize_val = minsize;
    let maxsize_val = maxsize;
    let autocommit_val = autocommit;

    pyo3_async_runtimes::tokio::future_into_py(py, async move {
        let pool = MysqlPool::new(opts);

        // Verify connectivity by acquiring and immediately releasing one connection
        let conn = pool.get_conn().await.map_err(FastMySQLError::from)?;
        drop(conn);

        Ok(Pool {
            inner: Arc::new(Mutex::new(Some(pool))),
            minsize: minsize_val,
            maxsize: maxsize_val,
            autocommit: autocommit_val,
        })
    })
}
