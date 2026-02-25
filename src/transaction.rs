//! Transaction wrapper

use crate::connection::ConnectionInner;
use crate::cursor::{Cursor, DictCursor};
use crate::errors::FastMySQLError;
use mysql_async::prelude::*;
use pyo3::prelude::*;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Transaction state tracking
pub struct TransactionState {
    pub completed: bool,
}

/// Python-facing Transaction class
#[pyclass]
pub struct Transaction {
    connection: Arc<Mutex<ConnectionInner>>,
    state: Arc<std::sync::Mutex<TransactionState>>,
}

impl Transaction {
    pub fn new(connection: Arc<Mutex<ConnectionInner>>) -> Self {
        Transaction {
            connection,
            state: Arc::new(std::sync::Mutex::new(TransactionState { completed: false })),
        }
    }
}

#[pymethods]
impl Transaction {
    /// Create a cursor within the transaction
    #[pyo3(signature = (cursor_class = None))]
    fn cursor(&self, cursor_class: Option<&str>) -> PyResult<PyObject> {
        Python::with_gil(|py| match cursor_class {
            Some("DictCursor") | Some("dict") => {
                let cursor = DictCursor::new(Arc::clone(&self.connection));
                Ok(cursor.into_pyobject(py)?.into_any().unbind())
            }
            _ => {
                let cursor = Cursor::new(Arc::clone(&self.connection));
                Ok(cursor.into_pyobject(py)?.into_any().unbind())
            }
        })
    }

    /// Commit the transaction
    fn commit<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let conn = Arc::clone(&self.connection);
        let state = Arc::clone(&self.state);

        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            // Check state first (sync mutex, no await)
            {
                let state_guard = state.lock().unwrap();
                if state_guard.completed {
                    return Err(FastMySQLError::Protocol(
                        "Transaction already completed".to_string(),
                    )
                    .into());
                }
            }

            // Now do the async work
            let mut guard = conn.lock().await;
            let conn = guard
                .conn
                .as_mut()
                .ok_or_else(|| FastMySQLError::Connection("Connection is closed".to_string()))?;

            conn.query_drop("COMMIT")
                .await
                .map_err(FastMySQLError::from)?;

            // Mark as completed
            {
                let mut state_guard = state.lock().unwrap();
                state_guard.completed = true;
            }

            Ok(())
        })
    }

    /// Rollback the transaction
    fn rollback<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let conn = Arc::clone(&self.connection);
        let state = Arc::clone(&self.state);

        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            // Check state first (sync mutex, no await)
            {
                let state_guard = state.lock().unwrap();
                if state_guard.completed {
                    return Err(FastMySQLError::Protocol(
                        "Transaction already completed".to_string(),
                    )
                    .into());
                }
            }

            // Now do the async work
            let mut guard = conn.lock().await;
            let conn = guard
                .conn
                .as_mut()
                .ok_or_else(|| FastMySQLError::Connection("Connection is closed".to_string()))?;

            conn.query_drop("ROLLBACK")
                .await
                .map_err(FastMySQLError::from)?;

            // Mark as completed
            {
                let mut state_guard = state.lock().unwrap();
                state_guard.completed = true;
            }

            Ok(())
        })
    }

    /// Async context manager: __aenter__ - begin transaction
    fn __aenter__<'py>(slf: PyRef<'py, Self>, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let conn = Arc::clone(&slf.connection);

        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let mut guard = conn.lock().await;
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

    /// Async context manager: __aexit__ - commit on success, rollback on exception
    fn __aexit__<'py>(
        &self,
        py: Python<'py>,
        exc_type: Option<PyObject>,
        _exc_val: Option<PyObject>,
        _exc_tb: Option<PyObject>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let has_exception = exc_type.is_some();
        let conn = Arc::clone(&self.connection);
        let state = Arc::clone(&self.state);

        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            // Check if already completed
            {
                let state_guard = state.lock().unwrap();
                if state_guard.completed {
                    return Ok(false);
                }
            }

            // Do the async work
            let mut guard = conn.lock().await;
            if let Some(conn) = guard.conn.as_mut() {
                if has_exception {
                    conn.query_drop("ROLLBACK")
                        .await
                        .map_err(FastMySQLError::from)?;
                } else {
                    conn.query_drop("COMMIT")
                        .await
                        .map_err(FastMySQLError::from)?;
                }
            }

            // Mark as completed
            {
                let mut state_guard = state.lock().unwrap();
                state_guard.completed = true;
            }

            Ok(false) // Don't suppress exceptions
        })
    }
}
