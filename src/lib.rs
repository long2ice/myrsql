//! MyRSQL - High-performance async MySQL driver for Python
//!
//! A fast asyncio MySQL driver powered by Rust and mysql_async.

use pyo3::prelude::*;

mod connection;
mod cursor;
mod errors;
mod pool;
mod transaction;
mod types;

pub use connection::{connect, Connection};
pub use cursor::{Cursor, DictCursor};
pub use errors::register_exceptions;
pub use pool::{create_pool, Pool};
pub use transaction::Transaction;

/// MyRSQL Python module
#[pymodule]
fn _myrsql(m: &Bound<'_, PyModule>) -> PyResult<()> {
    // Register exceptions
    errors::register_exceptions(m)?;

    // Register functions
    m.add_function(wrap_pyfunction!(connect, m)?)?;
    m.add_function(wrap_pyfunction!(create_pool, m)?)?;

    // Register classes
    m.add_class::<Connection>()?;
    m.add_class::<Pool>()?;
    m.add_class::<Cursor>()?;
    m.add_class::<DictCursor>()?;
    m.add_class::<Transaction>()?;

    Ok(())
}
