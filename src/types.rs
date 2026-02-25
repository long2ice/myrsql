//! MySQL to Python type conversions

use crate::errors::FastMySQLError;
use mysql_async::consts::ColumnType;
use mysql_async::Value;
use pyo3::prelude::*;
use pyo3::types::{
    PyBool, PyBytes, PyDate, PyDateTime, PyDict, PyFloat, PyInt, PyList, PyString, PyTime, PyTuple,
};

/// Convert a MySQL Value to a Python object
pub fn mysql_value_to_python(py: Python<'_>, value: Value) -> PyResult<PyObject> {
    match value {
        Value::NULL => Ok(py.None()),

        Value::Bytes(bytes) => {
            // Try to decode as UTF-8 string, fallback to bytes
            match String::from_utf8(bytes.clone()) {
                Ok(s) => Ok(PyString::new(py, &s).into()),
                Err(_) => Ok(PyBytes::new(py, &bytes).into()),
            }
        }

        Value::Int(i) => Ok(i.into_pyobject(py)?.into_any().unbind()),
        Value::UInt(u) => Ok(u.into_pyobject(py)?.into_any().unbind()),
        Value::Float(f) => Ok(f.into_pyobject(py)?.into_any().unbind()),
        Value::Double(d) => Ok(d.into_pyobject(py)?.into_any().unbind()),

        Value::Date(year, month, day, hour, minute, second, micro) => {
            if hour == 0 && minute == 0 && second == 0 && micro == 0 {
                // Pure date
                PyDate::new(py, year as i32, month, day).map(|d| d.into())
            } else {
                // DateTime
                PyDateTime::new(
                    py,
                    year as i32,
                    month,
                    day,
                    hour,
                    minute,
                    second,
                    micro,
                    None,
                )
                .map(|dt| dt.into())
            }
        }

        Value::Time(negative, days, hours, minutes, seconds, micros) => {
            // Convert to timedelta
            let total_seconds = (days as i64 * 86400)
                + (hours as i64 * 3600)
                + (minutes as i64 * 60)
                + (seconds as i64);

            let datetime_module = py.import("datetime")?;
            let timedelta_class = datetime_module.getattr("timedelta")?;

            let td = if negative {
                let pos_td = timedelta_class.call1((total_seconds, micros as i64))?;
                pos_td.call_method0("__neg__")?
            } else {
                timedelta_class.call1((total_seconds, micros as i64))?
            };

            Ok(td.into())
        }
    }
}

/// When the text protocol is used (parameterless queries), MySQL sends all column
/// values as raw bytes.  This helper converts `Value::Bytes` to the correct typed
/// `Value` variant using the column's declared type so that Python callers receive
/// `int` / `float` instead of `str` for numeric columns.
fn coerce_text_value(value: Value, col_type: ColumnType) -> Value {
    let Value::Bytes(ref bytes) = value else {
        return value; // Binary protocol already gave us the right variant
    };
    let s = match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(_) => return value,
    };
    match col_type {
        ColumnType::MYSQL_TYPE_TINY
        | ColumnType::MYSQL_TYPE_SHORT
        | ColumnType::MYSQL_TYPE_LONG
        | ColumnType::MYSQL_TYPE_LONGLONG
        | ColumnType::MYSQL_TYPE_INT24
        | ColumnType::MYSQL_TYPE_YEAR => {
            if let Ok(i) = s.parse::<i64>() {
                return Value::Int(i);
            }
            if let Ok(u) = s.parse::<u64>() {
                return Value::UInt(u);
            }
            value
        }
        ColumnType::MYSQL_TYPE_FLOAT => s
            .parse::<f32>()
            .map(Value::Float)
            .unwrap_or(value),
        ColumnType::MYSQL_TYPE_DOUBLE => s
            .parse::<f64>()
            .map(Value::Double)
            .unwrap_or(value),
        ColumnType::MYSQL_TYPE_DATE => {
            // "YYYY-MM-DD"
            let parts: Vec<&str> = s.splitn(3, '-').collect();
            if parts.len() == 3 {
                if let (Ok(y), Ok(m), Ok(d)) = (
                    parts[0].parse::<u16>(),
                    parts[1].parse::<u8>(),
                    parts[2].parse::<u8>(),
                ) {
                    return Value::Date(y, m, d, 0, 0, 0, 0);
                }
            }
            value
        }
        ColumnType::MYSQL_TYPE_DATETIME
        | ColumnType::MYSQL_TYPE_DATETIME2
        | ColumnType::MYSQL_TYPE_TIMESTAMP
        | ColumnType::MYSQL_TYPE_TIMESTAMP2 => {
            // "YYYY-MM-DD HH:MM:SS[.ffffff]"
            let (date_part, time_part) = s
                .split_once(' ')
                .unwrap_or((s, "0:0:0"));
            let date_parts: Vec<&str> = date_part.splitn(3, '-').collect();
            let (hms, micro_str) = time_part.split_once('.').unwrap_or((time_part, "0"));
            let time_parts: Vec<&str> = hms.splitn(3, ':').collect();
            if date_parts.len() == 3 && time_parts.len() == 3 {
                if let (Ok(y), Ok(mo), Ok(d), Ok(h), Ok(min), Ok(sec)) = (
                    date_parts[0].parse::<u16>(),
                    date_parts[1].parse::<u8>(),
                    date_parts[2].parse::<u8>(),
                    time_parts[0].parse::<u8>(),
                    time_parts[1].parse::<u8>(),
                    time_parts[2].parse::<u8>(),
                ) {
                    let micro = micro_str
                        .parse::<u32>()
                        .map(|v| {
                            // Pad/truncate to 6 digits
                            let digits = micro_str.len() as u32;
                            if digits < 6 {
                                v * 10u32.pow(6 - digits)
                            } else {
                                v / 10u32.pow(digits - 6)
                            }
                        })
                        .unwrap_or(0);
                    return Value::Date(y, mo, d, h, min, sec, micro);
                }
            }
            value
        }
        ColumnType::MYSQL_TYPE_TIME | ColumnType::MYSQL_TYPE_TIME2 => {
            // "[−]HHH:MM:SS[.ffffff]"
            let negative = s.starts_with('-');
            let s = s.trim_start_matches('-');
            let (hms, micro_str) = s.split_once('.').unwrap_or((s, "0"));
            let parts: Vec<&str> = hms.splitn(3, ':').collect();
            if parts.len() == 3 {
                if let (Ok(h), Ok(m), Ok(sec)) = (
                    parts[0].parse::<u32>(),
                    parts[1].parse::<u8>(),
                    parts[2].parse::<u8>(),
                ) {
                    let micro = micro_str
                        .parse::<u32>()
                        .map(|v| {
                            let digits = micro_str.len() as u32;
                            if digits < 6 {
                                v * 10u32.pow(6 - digits)
                            } else {
                                v / 10u32.pow(digits - 6)
                            }
                        })
                        .unwrap_or(0);
                    let days = h / 24;
                    let hours = (h % 24) as u8;
                    return Value::Time(negative, days, hours, m, sec, micro);
                }
            }
            value
        }
        _ => value,
    }
}

/// Convert a MySQL row to a Python tuple
pub fn convert_row_to_tuple(py: Python<'_>, row: mysql_async::Row) -> PyResult<Py<PyTuple>> {
    let columns = row.columns();
    let mut values: Vec<PyObject> = Vec::with_capacity(columns.len());

    for (i, col) in columns.iter().enumerate() {
        let raw: Value = row.get(i).unwrap_or(Value::NULL);
        let value = coerce_text_value(raw, col.column_type());
        values.push(mysql_value_to_python(py, value)?);
    }

    Ok(PyTuple::new(py, values)?.unbind())
}

/// Convert a MySQL row to a Python dict
pub fn convert_row_to_dict(py: Python<'_>, row: mysql_async::Row) -> PyResult<Py<PyDict>> {
    let columns = row.columns();
    let dict = PyDict::new(py);

    for (i, col) in columns.iter().enumerate() {
        let name = col.name_str();
        let raw: Value = row.get(i).unwrap_or(Value::NULL);
        let value = coerce_text_value(raw, col.column_type());
        let py_value = mysql_value_to_python(py, value)?;
        dict.set_item(name.as_ref(), py_value)?;
    }

    Ok(dict.unbind())
}

/// Convert Python object to MySQL Value for query parameters
pub fn python_to_mysql_value(py: Python<'_>, obj: &Bound<'_, PyAny>) -> PyResult<Value> {
    if obj.is_none() {
        return Ok(Value::NULL);
    }

    // Use is_instance_of for O(1) C-level type checks rather than extract-and-retry.
    // bool must be checked before int because Python's bool is a subclass of int.
    if obj.is_instance_of::<PyBool>() {
        let b: bool = obj.extract()?;
        return Ok(Value::Int(if b { 1 } else { 0 }));
    }

    if obj.is_instance_of::<PyInt>() {
        if let Ok(i) = obj.extract::<i64>() {
            return Ok(Value::Int(i));
        }
        if let Ok(u) = obj.extract::<u64>() {
            return Ok(Value::UInt(u));
        }
    }

    if obj.is_instance_of::<PyFloat>() {
        let f: f64 = obj.extract()?;
        return Ok(Value::Double(f));
    }

    if obj.is_instance_of::<PyString>() {
        let s: String = obj.extract()?;
        return Ok(Value::Bytes(s.into_bytes()));
    }

    if obj.is_instance_of::<PyBytes>() {
        let b: Vec<u8> = obj.extract()?;
        return Ok(Value::Bytes(b));
    }

    // Datetime types are less common; import the module only when needed.
    let datetime_module = py.import("datetime")?;

    // datetime.datetime (check before date since datetime is subclass of date)
    let datetime_class = datetime_module.getattr("datetime")?;
    if obj.is_instance(&datetime_class)? {
        let year: u16 = obj.getattr("year")?.extract()?;
        let month: u8 = obj.getattr("month")?.extract()?;
        let day: u8 = obj.getattr("day")?.extract()?;
        let hour: u8 = obj.getattr("hour")?.extract()?;
        let minute: u8 = obj.getattr("minute")?.extract()?;
        let second: u8 = obj.getattr("second")?.extract()?;
        let microsecond: u32 = obj.getattr("microsecond")?.extract()?;
        return Ok(Value::Date(
            year,
            month,
            day,
            hour,
            minute,
            second,
            microsecond,
        ));
    }

    // datetime.date
    let date_class = datetime_module.getattr("date")?;
    if obj.is_instance(&date_class)? {
        let year: u16 = obj.getattr("year")?.extract()?;
        let month: u8 = obj.getattr("month")?.extract()?;
        let day: u8 = obj.getattr("day")?.extract()?;
        return Ok(Value::Date(year, month, day, 0, 0, 0, 0));
    }

    // datetime.time
    let time_class = datetime_module.getattr("time")?;
    if obj.is_instance(&time_class)? {
        let hour: u8 = obj.getattr("hour")?.extract()?;
        let minute: u8 = obj.getattr("minute")?.extract()?;
        let second: u8 = obj.getattr("second")?.extract()?;
        let microsecond: u32 = obj.getattr("microsecond")?.extract()?;
        return Ok(Value::Time(false, 0, hour, minute, second, microsecond));
    }

    // datetime.timedelta
    let timedelta_class = datetime_module.getattr("timedelta")?;
    if obj.is_instance(&timedelta_class)? {
        let total_seconds: f64 = obj.call_method0("total_seconds")?.extract()?;
        let negative = total_seconds < 0.0;
        let total_seconds = total_seconds.abs();

        let days = (total_seconds / 86400.0) as u32;
        let remaining = total_seconds % 86400.0;
        let hours = (remaining / 3600.0) as u8;
        let remaining = remaining % 3600.0;
        let minutes = (remaining / 60.0) as u8;
        let seconds = (remaining % 60.0) as u8;
        let microseconds = ((total_seconds.fract()) * 1_000_000.0) as u32;

        return Ok(Value::Time(
            negative,
            days,
            hours,
            minutes,
            seconds,
            microseconds,
        ));
    }

    // Decimal - convert to string representation
    let decimal_module = py.import("decimal");
    if let Ok(decimal_mod) = decimal_module {
        let decimal_class = decimal_mod.getattr("Decimal")?;
        if obj.is_instance(&decimal_class)? {
            let s: String = obj.str()?.extract()?;
            return Ok(Value::Bytes(s.into_bytes()));
        }
    }

    // Fallback: try string conversion
    if let Ok(s) = obj.str() {
        let s: String = s.extract()?;
        return Ok(Value::Bytes(s.into_bytes()));
    }

    Err(FastMySQLError::TypeConversion(format!(
        "Cannot convert {} to MySQL value",
        obj.get_type().name()?
    ))
    .into())
}

/// Convert a sequence of Python objects to MySQL Values
pub fn python_args_to_mysql_params(
    py: Python<'_>,
    args: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<Value>> {
    match args {
        None => Ok(vec![]),
        Some(args) => {
            if args.is_none() {
                return Ok(vec![]);
            }

            // Handle sequence types (list, tuple)
            let sequence: &Bound<'_, PyAny> = args;
            let len = sequence.len()?;
            let mut params = Vec::with_capacity(len);

            for i in 0..len {
                let item = sequence.get_item(i)?;
                params.push(python_to_mysql_value(py, &item)?);
            }

            Ok(params)
        }
    }
}

/// Build column description tuple for DB-API 2.0 compliance
/// Returns: (name, type_code, display_size, internal_size, precision, scale, null_ok)
pub fn build_description(py: Python<'_>, columns: &[mysql_async::Column]) -> PyResult<Py<PyList>> {
    let list = PyList::empty(py);

    for col in columns {
        let name = col.name_str().to_string();
        let type_code = col.column_type() as i32;
        // MySQL doesn't provide all these values easily, so we use None for most
        let desc = PyTuple::new(
            py,
            &[
                name.into_pyobject(py)?.into_any().unbind(),
                type_code.into_pyobject(py)?.into_any().unbind(),
                py.None(), // display_size
                py.None(), // internal_size
                py.None(), // precision
                py.None(), // scale
                py.None(), // null_ok
            ],
        )?;
        list.append(desc)?;
    }

    Ok(list.unbind())
}
