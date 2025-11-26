use std::env;

use actix_web::{App, HttpResponse, HttpServer, get, middleware::Logger, post, web};
use billing::{
    DbPool,
    error::BillingError,
    schema::{transactions, wallets},
};
use chrono::{DateTime, Utc};
use diesel::{
    Connection, ExpressionMethods, OptionalExtension, PgConnection, QueryDsl, RunQueryDsl,
    dsl::exists, r2d2,
};
use dotenvy::dotenv;
use env_logger::Env;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
struct DebitQueryRequest {
    amount: u64,
}

#[derive(Debug, Deserialize)]
struct PaginationQuery {
    page: Option<i64>,
    count: Option<i64>,
}

#[derive(Debug, Serialize)]
struct DebitResponse {
    wallet_id: Uuid,
    new_balance: i64,
}

#[derive(Debug, Serialize)]
struct QueryResponse {
    wallet_id: Uuid,
    balance: i64,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
struct HistoryEntry {
    amount: i64,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
struct HistoryResponse {
    wallet_id: Uuid,
    history: Vec<HistoryEntry>,
}

#[post("/{wallet_id}/debit")]
async fn debit(
    path: web::Path<Uuid>,
    query: web::Query<DebitQueryRequest>,
    pool: web::Data<DbPool>,
) -> Result<HttpResponse, BillingError> {
    let wallet_id = path.into_inner();
    let DebitQueryRequest { amount } = query.into_inner();

    let mut conn = pool
        .get()
        .map_err(|err| BillingError::DatabaseConnection(err.to_string()))?;

    let (wallet_id, new_balance) = conn.transaction::<(Uuid, i64), BillingError, _>(|conn| {
        if !diesel::select(exists(wallets::table.find(&wallet_id)))
            .get_result::<bool>(conn)
            .map_err(|err| BillingError::DatabaseOperation(err.to_string()))?
        {
            return Err(BillingError::WalletNotFound(wallet_id));
        }

        let current_balance = wallets::table
            .find(&wallet_id)
            .select(wallets::balance)
            .first::<i64>(conn)
            .map_err(|err| BillingError::DatabaseOperation(err.to_string()))?;

        if current_balance < amount as i64 {
            return Err(BillingError::InsuficientFunds);
        }

        let (wallet_id, new_balance) = diesel::update(wallets::table.find(&wallet_id))
            .set(wallets::balance.eq(wallets::balance - amount as i64))
            .returning((wallets::user_id, wallets::balance))
            .get_result::<(Uuid, i64)>(conn)
            .map_err(|err| BillingError::DatabaseOperation(err.to_string()))?;

        diesel::insert_into(transactions::table)
            .values((
                transactions::wallet_id.eq(&wallet_id),
                transactions::amount.eq(-(amount as i64)),
            ))
            .execute(conn)?;

        Ok((wallet_id, new_balance))
    })?;

    Ok(HttpResponse::Ok().json(DebitResponse {
        wallet_id,
        new_balance,
    }))
}

#[get("/{wallet_id}")]
async fn get_wallet(
    path: web::Path<Uuid>,
    pool: web::Data<DbPool>,
) -> Result<HttpResponse, BillingError> {
    let wallet_id = path.into_inner();

    let mut conn = pool
        .get()
        .map_err(|err| BillingError::DatabaseConnection(err.to_string()))?;

    let (wallet_id, balance, created_at) = wallets::table
        .find(&wallet_id)
        .select((wallets::user_id, wallets::balance, wallets::created_at))
        .first::<(Uuid, i64, DateTime<Utc>)>(&mut conn)
        .optional()
        .map_err(|err| BillingError::DatabaseOperation(err.to_string()))?
        .ok_or(BillingError::WalletNotFound(wallet_id))?;

    Ok(HttpResponse::Ok().json(QueryResponse {
        wallet_id,
        balance,
        created_at,
    }))
}

#[get("/{wallet_id}/history")]
async fn history(
    path: web::Path<Uuid>,
    pagination: web::Query<PaginationQuery>,
    pool: web::Data<DbPool>,
) -> Result<HttpResponse, BillingError> {
    let wallet_id = path.into_inner();
    let PaginationQuery { page, count } = pagination.into_inner();
    let (page, count) = (page.unwrap_or(0).max(0), count.unwrap_or(10).clamp(1, 100));

    let mut conn = pool
        .get()
        .map_err(|err| BillingError::DatabaseConnection(err.to_string()))?;

    let entries = conn.transaction::<Vec<(i64, DateTime<Utc>)>, BillingError, _>(|conn| {
        if !diesel::select(exists(wallets::table.find(&wallet_id))).get_result::<bool>(conn)? {
            return Err(BillingError::WalletNotFound(wallet_id));
        }

        transactions::table
            .filter(transactions::wallet_id.eq(&wallet_id))
            .order(transactions::created_at.asc())
            .offset(count * page)
            .limit(count)
            .select((transactions::amount, transactions::created_at))
            .load::<(i64, DateTime<Utc>)>(conn)
            .map_err(|err| BillingError::DatabaseOperation(err.to_string()))
    })?;

    Ok(HttpResponse::Ok().json(HistoryResponse {
        wallet_id,
        history: entries
            .iter()
            .map(|(a, c)| HistoryEntry {
                amount: *a,
                created_at: *c,
            })
            .collect(),
    }))
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    dotenv().ok();
    env_logger::init_from_env(Env::default().default_filter_or("info"));

    let database_url = env::var("DATABASE_URL").expect("DATABASE_URL not set");
    let manager = r2d2::ConnectionManager::<PgConnection>::new(database_url);
    let pool = r2d2::Pool::builder()
        .build(manager)
        .expect("Failed to create database pool");

    HttpServer::new(move || {
        App::new()
            .wrap(Logger::default())
            .app_data(web::Data::new(pool.clone()))
            .service(debit)
            .service(get_wallet)
            .service(history)
    })
    .bind(("0.0.0.0", 8080))?
    .run()
    .await
}
