use actix_web::{HttpResponse, ResponseError};
use derive_more::Display;
use uuid::Uuid;

#[derive(Debug, Display)]
pub enum BillingError {
    InternalError(String),
    DatabaseConnection(String),
    DatabaseOperation(String),
    WalletNotFound(Uuid),
    InsuficientFunds,
}

impl ResponseError for BillingError {
    fn error_response(&self) -> actix_web::HttpResponse {
        match self {
            BillingError::InternalError(msg) => {
                HttpResponse::InternalServerError().json(format!("Erro interno: {msg}"))
            }
            BillingError::DatabaseConnection(msg) => HttpResponse::InternalServerError()
                .json(format!("Erro de conexão com o banco de dados: {msg}")),
            BillingError::DatabaseOperation(msg) => HttpResponse::InternalServerError()
                .json(format!("Erro ao operar no banco de dados: {msg}")),
            BillingError::WalletNotFound(wallet_id) => {
                HttpResponse::NotFound().json(format!("Carteira com ID {wallet_id} não encontrada"))
            }
            BillingError::InsuficientFunds => {
                HttpResponse::BadRequest().json("Recursos insuficientes na carteira")
            }
        }
    }
}

impl Into<diesel::result::Error> for BillingError {
    fn into(self) -> diesel::result::Error {
        match self {
            BillingError::WalletNotFound(_) => diesel::result::Error::NotFound,
            _ => diesel::result::Error::RollbackTransaction,
        }
    }
}

impl From<diesel::result::Error> for BillingError {
    fn from(value: diesel::result::Error) -> Self {
        match value {
            anything => BillingError::DatabaseOperation(anything.to_string()),
        }
    }
}
