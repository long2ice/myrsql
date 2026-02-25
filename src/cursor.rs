//! Cursor implementations for query execution

use crate::connection::ConnectionInner;
use crate::errors::FastMySQLError;
use crate::types::{
    build_description, convert_row_to_dict, convert_row_to_tuple, python_args_to_mysql_params,
};
use mysql_async::prelude::*;
use mysql_async::{Column, Row, Value};
use pyo3::prelude::*;
use pyo3::types::PyList;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Stored query results
#[derive(Clone)]
pub struct QueryResult {
    pub rows: Vec<Row>,
    pub columns: Vec<Column>,
    pub row_index: usize,
    pub rowcount: i64,
    pub lastrowid: Option<u64>,
}

/// Base Cursor - returns rows as tuples
#[pyclass]
pub struct Cursor {
    connection: Arc<Mutex<ConnectionInner>>,
    result: Arc<std::sync::Mutex<Option<QueryResult>>>,
    arraysize: usize,
}

impl Cursor {
    pub fn new(connection: Arc<Mutex<ConnectionInner>>) -> Self {
        Cursor {
            connection,
            result: Arc::new(std::sync::Mutex::new(None)),
            arraysize: 1,
        }
    }
}

/// Format a query with `%s` placeholders by inlining the given `Value`s as escaped SQL
/// literals.  Uses mysql_async's `Value::as_sql()` for safe escaping, matching the text
/// protocol approach used by asyncmy/aiomysql.  This avoids a COM_STMT_PREPARE round-trip.
///
/// `%%` in the query is unescaped to a literal `%`.
fn inline_query_params(query: &str, params: &[Value]) -> String {
    let mut result = String::with_capacity(query.len() + params.len() * 16);
    let mut param_iter = params.iter();
    let mut chars = query.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '%' {
            match chars.peek().copied() {
                Some('s') => {
                    chars.next();
                    match param_iter.next() {
                        Some(v) => result.push_str(&v.as_sql(false)),
                        None => result.push_str("NULL"),
                    }
                }
                Some('%') => {
                    chars.next();
                    result.push('%');
                }
                _ => result.push(c),
            }
        } else {
            result.push(c);
        }
    }

    result
}

/// Convert %s style placeholders to ? style for mysql_async binary protocol.
/// Kept for `executemany` which still uses `exec_batch`.
#[inline]
fn convert_placeholders(query: &str) -> std::borrow::Cow<'_, str> {
    if !query.contains("%s") {
        return std::borrow::Cow::Borrowed(query);
    }

    let mut result = String::with_capacity(query.len());
    let mut chars = query.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '%' {
            if let Some(&next) = chars.peek() {
                if next == 's' {
                    result.push('?');
                    chars.next();
                    continue;
                } else if next == '%' {
                    result.push('%');
                    chars.next();
                    continue;
                }
            }
        }
        result.push(c);
    }

    std::borrow::Cow::Owned(result)
}

/// Case-insensitive keyword prefix match with word boundary check
#[inline]
fn starts_with_keyword(s: &str, keyword: &str) -> bool {
    s.len() >= keyword.len()
        && s[..keyword.len()].eq_ignore_ascii_case(keyword)
        && (s.len() == keyword.len() || !s.as_bytes()[keyword.len()].is_ascii_alphabetic())
}

/// Build a multi-row INSERT/REPLACE by inlining all parameter sets into a single VALUES clause.
///
/// Transforms:
///   INSERT INTO t (a, b) VALUES (?, ?)  + [[v1a, v1b], [v2a, v2b]]
/// Into:
///   INSERT INTO t (a, b) VALUES (v1a, v1b),(v2a, v2b)
///
/// Sending one packet is dramatically faster than N individual COM_STMT_EXECUTE commands.
/// Returns None if the query is not eligible for this optimisation.
fn build_bulk_insert(query: &str, all_params: &[Vec<Value>]) -> Option<String> {
    if all_params.is_empty() {
        return None;
    }

    // Only applies to INSERT / REPLACE statements
    let trimmed = query.trim_start();
    if !starts_with_keyword(trimmed, "INSERT") && !starts_with_keyword(trimmed, "REPLACE") {
        return None;
    }

    // Locate the VALUES keyword (last occurrence avoids false matches in subqueries)
    let upper = query.to_ascii_uppercase();
    let values_pos = upper.rfind("VALUES")?;

    // Confirm it is a word boundary (not e.g. part of a column name)
    let bytes = query.as_bytes();
    if values_pos > 0 && bytes[values_pos - 1].is_ascii_alphabetic() {
        return None;
    }
    let after_kw = values_pos + 6; // length of "VALUES"
    if after_kw < bytes.len() && bytes[after_kw].is_ascii_alphanumeric() {
        return None;
    }

    let row_template = query[after_kw..].trim_start();
    if !row_template.starts_with('(') {
        return None;
    }

    // All rows must have the same param count and it must match the template's placeholders
    let per_row = all_params[0].len();
    let placeholders = row_template.chars().filter(|&c| c == '?').count();
    if placeholders == 0 || placeholders != per_row {
        return None;
    }
    if all_params.iter().any(|r| r.len() != per_row) {
        return None;
    }

    let prefix = &query[..after_kw]; // "INSERT INTO t (a, b) VALUES"
    let mut result =
        String::with_capacity(prefix.len() + all_params.len() * (per_row * 20 + 4));
    result.push_str(prefix);

    for (row_idx, row_params) in all_params.iter().enumerate() {
        if row_idx > 0 {
            result.push(',');
        }
        let mut pit = row_params.iter();
        for c in row_template.chars() {
            if c == '?' {
                match pit.next() {
                    Some(v) => result.push_str(&v.as_sql(false)),
                    None => return None,
                }
            } else {
                result.push(c);
            }
        }
    }

    Some(result)
}

/// Check if query is a SELECT-like statement that returns rows
#[inline]
fn is_select_query(query: &str) -> bool {
    let trimmed = query.trim_start();
    starts_with_keyword(trimmed, "SELECT")
        || starts_with_keyword(trimmed, "SHOW")
        || starts_with_keyword(trimmed, "DESCRIBE")
        || starts_with_keyword(trimmed, "EXPLAIN")
        || starts_with_keyword(trimmed, "DESC")
}

#[pymethods]
impl Cursor {
    /// Execute a single query
    #[pyo3(signature = (query, args = None))]
    fn execute<'py>(
        &mut self,
        py: Python<'py>,
        query: String,
        args: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let conn = Arc::clone(&self.connection);
        let params = python_args_to_mysql_params(py, args.as_ref())?;
        let result_holder = Arc::clone(&self.result);

        {
            let mut guard = result_holder.lock().unwrap();
            *guard = None;
        }

        let is_select = is_select_query(&query);
        // Inline params into the query string (text protocol) before entering the async block.
        // This avoids the COM_STMT_PREPARE + COM_STMT_EXECUTE round-trips of the binary
        // protocol, matching what asyncmy/aiomysql do.  coerce_text_value() in types.rs
        // ensures the response values are still properly typed.
        let query = if params.is_empty() {
            query
        } else {
            inline_query_params(&query, &params)
        };

        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let mut guard = conn.lock().await;
            let mysql_conn = guard
                .conn
                .as_mut()
                .ok_or_else(|| FastMySQLError::Connection("Connection is closed".to_string()))?;

            if is_select {
                let mut result = mysql_conn
                    .query_iter(&query)
                    .await
                    .map_err(FastMySQLError::from)?;
                let columns = result
                    .columns()
                    .map(|c| c.as_ref().to_vec())
                    .unwrap_or_default();
                let rows: Vec<Row> = result.collect().await.map_err(FastMySQLError::from)?;
                let rowcount = rows.len() as i64;
                let mut holder = result_holder.lock().unwrap();
                *holder = Some(QueryResult {
                    rows,
                    columns,
                    row_index: 0,
                    rowcount,
                    lastrowid: None,
                });
            } else {
                mysql_conn
                    .query_drop(&query)
                    .await
                    .map_err(FastMySQLError::from)?;

                let affected_rows = mysql_conn.affected_rows();
                let last_insert_id = mysql_conn.last_insert_id();
                let mut holder = result_holder.lock().unwrap();
                *holder = Some(QueryResult {
                    rows: Vec::new(),
                    columns: Vec::new(),
                    row_index: 0,
                    rowcount: affected_rows as i64,
                    lastrowid: last_insert_id,
                });
            }

            Ok(())
        })
    }

    /// Execute a query with multiple parameter sets
    #[pyo3(signature = (query, args_list))]
    fn executemany<'py>(
        &mut self,
        py: Python<'py>,
        query: String,
        args_list: Bound<'py, PyList>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let conn = Arc::clone(&self.connection);

        let mut all_params: Vec<Vec<Value>> = Vec::with_capacity(args_list.len());
        for item in args_list.iter() {
            let params = python_args_to_mysql_params(py, Some(&item))?;
            all_params.push(params);
        }

        let result_holder = Arc::clone(&self.result);
        {
            let mut guard = result_holder.lock().unwrap();
            *guard = None;
        }

        let query_converted = convert_placeholders(&query).into_owned();

        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let mut guard = conn.lock().await;
            let mysql_conn = guard
                .conn
                .as_mut()
                .ok_or_else(|| FastMySQLError::Connection("Connection is closed".to_string()))?;

            // For INSERT/REPLACE: collapse N rows into one multi-row VALUES query (one round-trip).
            // Fall back to exec_batch for UPDATE/non-INSERT or when inlining isn't applicable.
            if let Some(bulk_query) = build_bulk_insert(&query_converted, &all_params) {
                mysql_conn
                    .query_drop(bulk_query)
                    .await
                    .map_err(FastMySQLError::from)?;
            } else {
                mysql_conn
                    .exec_batch(&query_converted, all_params)
                    .await
                    .map_err(FastMySQLError::from)?;
            }

            Ok(())
        })
    }

    /// Fetch one row
    fn fetchone(&mut self, py: Python<'_>) -> PyResult<Option<PyObject>> {
        let mut guard = self.result.lock().unwrap();
        if let Some(ref mut result) = *guard {
            if result.row_index < result.rows.len() {
                let row = result.rows[result.row_index].clone();
                result.row_index += 1;
                let tuple = convert_row_to_tuple(py, row)?;
                return Ok(Some(tuple.into()));
            }
        }
        Ok(None)
    }

    /// Fetch multiple rows
    #[pyo3(signature = (size = None))]
    fn fetchmany(&mut self, py: Python<'_>, size: Option<usize>) -> PyResult<PyObject> {
        let size = size.unwrap_or(self.arraysize);
        let list = PyList::empty(py);

        for _ in 0..size {
            if let Some(row) = self.fetchone(py)? {
                list.append(row)?;
            } else {
                break;
            }
        }

        Ok(list.into())
    }

    /// Fetch all remaining rows
    fn fetchall(&mut self, py: Python<'_>) -> PyResult<PyObject> {
        let list = PyList::empty(py);

        while let Some(row) = self.fetchone(py)? {
            list.append(row)?;
        }

        Ok(list.into())
    }

    /// Close the cursor
    fn close(&mut self) -> PyResult<()> {
        let mut guard = self.result.lock().unwrap();
        *guard = None;
        Ok(())
    }

    /// Number of rows affected
    #[getter]
    fn rowcount(&self) -> i64 {
        let guard = self.result.lock().unwrap();
        guard.as_ref().map(|r| r.rowcount).unwrap_or(-1)
    }

    /// Last inserted row ID
    #[getter]
    fn lastrowid(&self) -> Option<u64> {
        let guard = self.result.lock().unwrap();
        guard.as_ref().and_then(|r| r.lastrowid)
    }

    /// Get/set array size for fetchmany
    #[getter]
    fn arraysize(&self) -> usize {
        self.arraysize
    }

    #[setter]
    fn set_arraysize(&mut self, size: usize) {
        self.arraysize = size;
    }

    /// Column descriptions (name, type_code, etc.)
    #[getter]
    fn description(&self, py: Python<'_>) -> PyResult<Option<PyObject>> {
        let guard = self.result.lock().unwrap();
        if let Some(ref result) = *guard {
            if !result.columns.is_empty() {
                let desc = build_description(py, &result.columns)?;
                return Ok(Some(desc.into()));
            }
        }
        Ok(None)
    }

    /// Async context manager: __aenter__
    fn __aenter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    /// Async context manager: __aexit__
    fn __aexit__(
        &mut self,
        _py: Python<'_>,
        _exc_type: Option<PyObject>,
        _exc_val: Option<PyObject>,
        _exc_tb: Option<PyObject>,
    ) -> PyResult<bool> {
        self.close()?;
        Ok(false)
    }

    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__(&mut self, py: Python<'_>) -> PyResult<Option<PyObject>> {
        self.fetchone(py)
    }
}

/// DictCursor - returns rows as dictionaries
#[pyclass]
pub struct DictCursor {
    connection: Arc<Mutex<ConnectionInner>>,
    result: Arc<std::sync::Mutex<Option<QueryResult>>>,
    arraysize: usize,
}

impl DictCursor {
    pub fn new(connection: Arc<Mutex<ConnectionInner>>) -> Self {
        DictCursor {
            connection,
            result: Arc::new(std::sync::Mutex::new(None)),
            arraysize: 1,
        }
    }
}

#[pymethods]
impl DictCursor {
    /// Execute a single query
    #[pyo3(signature = (query, args = None))]
    fn execute<'py>(
        &mut self,
        py: Python<'py>,
        query: String,
        args: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let conn = Arc::clone(&self.connection);
        let params = python_args_to_mysql_params(py, args.as_ref())?;
        let result_holder = Arc::clone(&self.result);

        {
            let mut guard = result_holder.lock().unwrap();
            *guard = None;
        }

        let is_select = is_select_query(&query);
        let query = if params.is_empty() {
            query
        } else {
            inline_query_params(&query, &params)
        };

        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let mut guard = conn.lock().await;
            let mysql_conn = guard
                .conn
                .as_mut()
                .ok_or_else(|| FastMySQLError::Connection("Connection is closed".to_string()))?;

            if is_select {
                let mut result = mysql_conn
                    .query_iter(&query)
                    .await
                    .map_err(FastMySQLError::from)?;
                let columns = result
                    .columns()
                    .map(|c| c.as_ref().to_vec())
                    .unwrap_or_default();
                let rows: Vec<Row> = result.collect().await.map_err(FastMySQLError::from)?;
                let rowcount = rows.len() as i64;
                let mut holder = result_holder.lock().unwrap();
                *holder = Some(QueryResult {
                    rows,
                    columns,
                    row_index: 0,
                    rowcount,
                    lastrowid: None,
                });
            } else {
                mysql_conn
                    .query_drop(&query)
                    .await
                    .map_err(FastMySQLError::from)?;

                let affected_rows = mysql_conn.affected_rows();
                let last_insert_id = mysql_conn.last_insert_id();
                let mut holder = result_holder.lock().unwrap();
                *holder = Some(QueryResult {
                    rows: Vec::new(),
                    columns: Vec::new(),
                    row_index: 0,
                    rowcount: affected_rows as i64,
                    lastrowid: last_insert_id,
                });
            }

            Ok(())
        })
    }

    /// Execute many
    #[pyo3(signature = (query, args_list))]
    fn executemany<'py>(
        &mut self,
        py: Python<'py>,
        query: String,
        args_list: Bound<'py, PyList>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let conn = Arc::clone(&self.connection);

        let mut all_params: Vec<Vec<Value>> = Vec::with_capacity(args_list.len());
        for item in args_list.iter() {
            let params = python_args_to_mysql_params(py, Some(&item))?;
            all_params.push(params);
        }

        let result_holder = Arc::clone(&self.result);
        {
            let mut guard = result_holder.lock().unwrap();
            *guard = None;
        }

        let query_converted = convert_placeholders(&query).into_owned();

        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let mut guard = conn.lock().await;
            let mysql_conn = guard
                .conn
                .as_mut()
                .ok_or_else(|| FastMySQLError::Connection("Connection is closed".to_string()))?;

            if let Some(bulk_query) = build_bulk_insert(&query_converted, &all_params) {
                mysql_conn
                    .query_drop(bulk_query)
                    .await
                    .map_err(FastMySQLError::from)?;
            } else {
                mysql_conn
                    .exec_batch(&query_converted, all_params)
                    .await
                    .map_err(FastMySQLError::from)?;
            }

            Ok(())
        })
    }

    /// Fetch one row as dict
    fn fetchone(&mut self, py: Python<'_>) -> PyResult<Option<PyObject>> {
        let mut guard = self.result.lock().unwrap();
        if let Some(ref mut result) = *guard {
            if result.row_index < result.rows.len() {
                let row = result.rows[result.row_index].clone();
                result.row_index += 1;
                let dict = convert_row_to_dict(py, row)?;
                return Ok(Some(dict.into()));
            }
        }
        Ok(None)
    }

    /// Fetch many rows as dicts
    #[pyo3(signature = (size = None))]
    fn fetchmany(&mut self, py: Python<'_>, size: Option<usize>) -> PyResult<PyObject> {
        let size = size.unwrap_or(self.arraysize);
        let list = PyList::empty(py);

        for _ in 0..size {
            if let Some(row) = self.fetchone(py)? {
                list.append(row)?;
            } else {
                break;
            }
        }

        Ok(list.into())
    }

    /// Fetch all as dicts
    fn fetchall(&mut self, py: Python<'_>) -> PyResult<PyObject> {
        let list = PyList::empty(py);

        while let Some(row) = self.fetchone(py)? {
            list.append(row)?;
        }

        Ok(list.into())
    }

    fn close(&mut self) -> PyResult<()> {
        let mut guard = self.result.lock().unwrap();
        *guard = None;
        Ok(())
    }

    #[getter]
    fn rowcount(&self) -> i64 {
        let guard = self.result.lock().unwrap();
        guard.as_ref().map(|r| r.rowcount).unwrap_or(-1)
    }

    #[getter]
    fn lastrowid(&self) -> Option<u64> {
        let guard = self.result.lock().unwrap();
        guard.as_ref().and_then(|r| r.lastrowid)
    }

    #[getter]
    fn arraysize(&self) -> usize {
        self.arraysize
    }

    #[setter]
    fn set_arraysize(&mut self, size: usize) {
        self.arraysize = size;
    }

    #[getter]
    fn description(&self, py: Python<'_>) -> PyResult<Option<PyObject>> {
        let guard = self.result.lock().unwrap();
        if let Some(ref result) = *guard {
            if !result.columns.is_empty() {
                let desc = build_description(py, &result.columns)?;
                return Ok(Some(desc.into()));
            }
        }
        Ok(None)
    }

    fn __aenter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __aexit__(
        &mut self,
        _py: Python<'_>,
        _exc_type: Option<PyObject>,
        _exc_val: Option<PyObject>,
        _exc_tb: Option<PyObject>,
    ) -> PyResult<bool> {
        self.close()?;
        Ok(false)
    }

    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__(&mut self, py: Python<'_>) -> PyResult<Option<PyObject>> {
        self.fetchone(py)
    }
}
