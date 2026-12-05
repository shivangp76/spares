//! SQLite's math functions that spares' SQL uses, `pow` (and `power`), `exp` and `ln`, for an SQLite
//! built without them.
//!
//! FSRS's forgetting curve is computed in SQL to search and order the queue by retrievability (see
//! `schedulers::fsrs::utils`). The SQLite that libsqlite3-sys bundles has these functions only when
//! built with `LIBSQLITE3_FLAGS="-DSQLITE_ENABLE_MATH_FUNCTIONS"`. This repository's
//! `.cargo/config.toml` sets it, but `cargo install` (from crates.io or `--git`) doesn't read that
//! file, so an installed spares would fail on `no such function: pow`. [`install`] registers these
//! functions in Rust on every connection opened afterwards, if the SQLite lacks them. The browser's
//! SQLite (sqlite-wasm-rs) has them already.
//!
//! They behave as SQLite's own: a NULL or non-numeric argument, or a result that isn't a number
//! (NaN), gives NULL, as does `ln` of a number that isn't positive.

use std::ffi::c_char;
use std::ffi::c_int;

use libsqlite3_sys as ffi;

/// The functions, with their number of arguments.
const FUNCTIONS: [(&std::ffi::CStr, c_int, ScalarFunction); 4] = [
    (c"pow", 2, pow),
    (c"power", 2, pow),
    (c"exp", 1, exp),
    (c"ln", 1, ln),
];

type ScalarFunction =
    unsafe extern "C" fn(*mut ffi::sqlite3_context, c_int, *mut *mut ffi::sqlite3_value);

/// Makes every SQLite connection that this process opens afterwards have the math functions, if
/// this build of SQLite lacks them. Call it before opening any database, at the start of `main`.
/// Calling it again does nothing.
pub fn install() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        // SAFETY: both only read SQLite's static configuration or add to its list of automatic
        // extensions, which is safe from any thread; `register_on_open` has the signature SQLite
        // calls it with.
        unsafe {
            if ffi::sqlite3_compileoption_used(c"ENABLE_MATH_FUNCTIONS".as_ptr()) != 0 {
                return;
            }
            let rc = ffi::sqlite3_auto_extension(Some(register_on_open));
            if rc != ffi::SQLITE_OK {
                log::error!("could not add SQLite's math functions (error {rc})");
            }
        }
    });
}

/// Called by SQLite for each new connection, after [`install`].
unsafe extern "C" fn register_on_open(
    db: *mut ffi::sqlite3,
    _error: *mut *mut c_char,
    _api: *const ffi::sqlite3_api_routines,
) -> c_int {
    // SAFETY: SQLite passes the connection it is opening.
    unsafe { register(db) }
}

/// Registers the functions on the connection `db`, in place of any of the same name.
///
/// # Safety
/// `db` must be an open connection, not in use on another thread meanwhile.
pub(crate) unsafe fn register(db: *mut ffi::sqlite3) -> c_int {
    for (name, arguments, function) in FUNCTIONS {
        // SAFETY: `db` is an open connection, `name` is NUL-terminated and static, and the
        // function only reads its arguments and sets its result.
        let rc = unsafe {
            ffi::sqlite3_create_function_v2(
                db,
                name.as_ptr(),
                arguments,
                ffi::SQLITE_UTF8 | ffi::SQLITE_DETERMINISTIC | ffi::SQLITE_INNOCUOUS,
                std::ptr::null_mut(),
                Some(function),
                None,
                None,
                None,
            )
        };
        if rc != ffi::SQLITE_OK {
            return rc;
        }
    }
    ffi::SQLITE_OK
}

/// Argument `index` as a number, or None if it is NULL or not numeric.
///
/// # Safety
/// `argv` must hold more than `index` values, as SQLite passes them.
unsafe fn number(argv: *mut *mut ffi::sqlite3_value, index: usize) -> Option<f64> {
    // SAFETY: as the caller promises
    unsafe {
        let value = *argv.add(index);
        match ffi::sqlite3_value_numeric_type(value) {
            ffi::SQLITE_INTEGER | ffi::SQLITE_FLOAT => Some(ffi::sqlite3_value_double(value)),
            _ => None,
        }
    }
}

/// Sets the result to `value`, or NULL if it is None or NaN.
///
/// # Safety
/// `context` must be the context SQLite passed.
unsafe fn set_result(context: *mut ffi::sqlite3_context, value: Option<f64>) {
    // SAFETY: as the caller promises
    unsafe {
        match value.filter(|value| !value.is_nan()) {
            Some(value) => ffi::sqlite3_result_double(context, value),
            None => ffi::sqlite3_result_null(context),
        }
    }
}

unsafe extern "C" fn pow(
    context: *mut ffi::sqlite3_context,
    _arguments: c_int,
    argv: *mut *mut ffi::sqlite3_value,
) {
    // SAFETY: registered with 2 arguments
    unsafe {
        let result = number(argv, 0).zip(number(argv, 1)).map(|(x, y)| x.powf(y));
        set_result(context, result);
    }
}

unsafe extern "C" fn exp(
    context: *mut ffi::sqlite3_context,
    _arguments: c_int,
    argv: *mut *mut ffi::sqlite3_value,
) {
    // SAFETY: registered with 1 argument
    unsafe { set_result(context, number(argv, 0).map(f64::exp)) }
}

unsafe extern "C" fn ln(
    context: *mut ffi::sqlite3_context,
    _arguments: c_int,
    argv: *mut *mut ffi::sqlite3_value,
) {
    // SAFETY: registered with 1 argument
    unsafe { set_result(context, number(argv, 0).filter(|x| *x > 0.0).map(f64::ln)) }
}

#[cfg(test)]
mod tests {
    use sqlx::Connection;
    use sqlx::Row;
    use sqlx::SqliteConnection;

    /// Calls with numbers, NULL, text and arguments out of each function's domain
    const CALLS: [&str; 12] = [
        "pow(2, 10)",
        "power(2.0, 0.5)",
        "pow(0.9, -1.0 / 0.2)",
        "pow(-8.0, 1.0 / 3.0)",
        "pow(NULL, 2)",
        "pow('a', 2)",
        "pow('4', 0.5)",
        "exp(1.0)",
        "exp(-700.5)",
        "ln(2.5)",
        "ln(0)",
        "ln(-1.0)",
    ];

    async fn results(conn: &mut SqliteConnection) -> Vec<Option<f64>> {
        let row = sqlx::query(sqlx::AssertSqlSafe(format!("SELECT {}", CALLS.join(", "))))
            .fetch_one(conn)
            .await
            .unwrap();
        (0..CALLS.len()).map(|i| row.get(i)).collect()
    }

    #[tokio::test]
    async fn the_functions_give_what_sqlites_own_give() {
        // This repository's builds have SQLite's own functions to compare with (`.cargo/config.toml`)
        let mut builtin = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        let mut ours = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        {
            let mut handle = ours.lock_handle().await.unwrap();
            // SAFETY: the handle is locked for this task while it registers
            let rc = unsafe { super::register(handle.as_raw_handle().as_ptr()) };
            assert_eq!(rc, libsqlite3_sys::SQLITE_OK);
        }
        let ours = results(&mut ours).await;
        // SAFETY: reads SQLite's static configuration
        if unsafe { libsqlite3_sys::sqlite3_compileoption_used(c"ENABLE_MATH_FUNCTIONS".as_ptr()) }
            != 0
        {
            assert_eq!(ours, results(&mut builtin).await);
        }
        assert_eq!(ours[0], Some(1024.0));
        assert_eq!(ours[6], Some(2.0));
        assert_eq!(
            CALLS
                .iter()
                .zip(&ours)
                .filter(|(_, r)| r.is_none())
                .map(|(c, _)| *c)
                .collect::<Vec<_>>(),
            [
                "pow(-8.0, 1.0 / 3.0)",
                "pow(NULL, 2)",
                "pow('a', 2)",
                "ln(0)",
                "ln(-1.0)"
            ]
        );
    }

    /// Built with `LIBSQLITE3_FLAGS=""`, this checks the functions [`super::install`] adds.
    #[tokio::test]
    async fn after_install_every_connection_has_them() {
        super::install();
        let mut conn = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        let (pow, exp, ln): (f64, f64, f64) = sqlx::query_as("SELECT pow(3, 2), exp(0), ln(1)")
            .fetch_one(&mut conn)
            .await
            .unwrap();
        assert_eq!((pow, exp, ln), (9.0, 1.0, 0.0));
    }
}
