// @generated automatically by Diesel CLI.

diesel::table! {
    transactions (id) {
        id -> Uuid,
        wallet_id -> Nullable<Uuid>,
        amount -> Int8,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    wallets (user_id) {
        user_id -> Uuid,
        balance -> Int8,
        created_at -> Timestamptz,
    }
}

diesel::joinable!(transactions -> wallets (wallet_id));

diesel::allow_tables_to_appear_in_same_query!(
    transactions,
    wallets,
);
