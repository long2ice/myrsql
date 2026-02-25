//! Error types and Python exception mappings

use pyo3::create_exception;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;
use thiserror::Error;

// Create Python exception hierarchy (DB-API 2.0 compliant)
create_exception!(myrsql, Error, PyException);
create_exception!(myrsql, DatabaseError, Error);
create_exception!(myrsql, InterfaceError, Error);
create_exception!(myrsql, OperationalError, DatabaseError);
create_exception!(myrsql, ProgrammingError, DatabaseError);
create_exception!(myrsql, IntegrityError, DatabaseError);
create_exception!(myrsql, DataError, DatabaseError);
create_exception!(myrsql, NotSupportedError, DatabaseError);
create_exception!(myrsql, InternalError, DatabaseError);

/// Internal error type that maps to Python exceptions
#[derive(Error, Debug)]
pub enum FastMySQLError {
    #[error("Connection error: {0}")]
    Connection(String),

    #[error("Query error: {0}")]
    Query(String),

    #[error("Pool error: {0}")]
    Pool(String),

    #[error("Type conversion error: {0}")]
    TypeConversion(String),

    #[error("Protocol error: {0}")]
    Protocol(String),

    #[error("Timeout error: {0}")]
    Timeout(String),

    #[error("Cursor error: {0}")]
    Cursor(String),
}

impl From<mysql_async::Error> for FastMySQLError {
    fn from(err: mysql_async::Error) -> Self {
        match &err {
            mysql_async::Error::Io(_) => FastMySQLError::Connection(err.to_string()),
            mysql_async::Error::Server(server_err) => {
                // Map MySQL server error codes to appropriate error types
                match server_err.code {
                    // Integrity errors (constraint violations)
                    1062 | 1169 | 1216 | 1217 | 1451 | 1452 => {
                        FastMySQLError::Query(err.to_string())
                    }
                    // Syntax/programming errors
                    1064 | 1146 | 1054 => FastMySQLError::Query(err.to_string()),
                    // Default to query error
                    _ => FastMySQLError::Query(err.to_string()),
                }
            }
            mysql_async::Error::Driver(_) => FastMySQLError::Protocol(err.to_string()),
            mysql_async::Error::Url(_) => FastMySQLError::Connection(err.to_string()),
            _ => FastMySQLError::Protocol(err.to_string()),
        }
    }
}

impl From<FastMySQLError> for PyErr {
    fn from(err: FastMySQLError) -> PyErr {
        match err {
            FastMySQLError::Connection(msg) => OperationalError::new_err(msg),
            FastMySQLError::Query(msg) => ProgrammingError::new_err(msg),
            FastMySQLError::Pool(msg) => OperationalError::new_err(msg),
            FastMySQLError::TypeConversion(msg) => DataError::new_err(msg),
            FastMySQLError::Protocol(msg) => InterfaceError::new_err(msg),
            FastMySQLError::Timeout(msg) => OperationalError::new_err(msg),
            FastMySQLError::Cursor(msg) => ProgrammingError::new_err(msg),
        }
    }
}

/// Register exception types in the Python module
pub fn register_exceptions(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("Error", m.py().get_type::<Error>())?;
    m.add("DatabaseError", m.py().get_type::<DatabaseError>())?;
    m.add("InterfaceError", m.py().get_type::<InterfaceError>())?;
    m.add("OperationalError", m.py().get_type::<OperationalError>())?;
    m.add("ProgrammingError", m.py().get_type::<ProgrammingError>())?;
    m.add("IntegrityError", m.py().get_type::<IntegrityError>())?;
    m.add("DataError", m.py().get_type::<DataError>())?;
    m.add("NotSupportedError", m.py().get_type::<NotSupportedError>())?;
    m.add("InternalError", m.py().get_type::<InternalError>())?;
    Ok(())
}
