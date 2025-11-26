use diesel::{PgConnection, r2d2};

pub type DbPool = r2d2::Pool<r2d2::ConnectionManager<PgConnection>>;

pub mod error;
pub mod schema;
