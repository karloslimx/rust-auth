use vercel_runtime::{run, Body, Error, Request, Response};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct LoginRequest {
    email: String,
    password: String,
}

#[derive(Serialize)]
struct LoginResponse {
    token: String,
    user_id: i32,
}

async fn handler(req: Request) -> Result<Response<Body>, Error> {
    let body: LoginRequest = serde_json::from_slice(&req.body())?;
    
    // Conectar ao Neon
    let client = tokio_postgres::connect(&std::env::var("DATABASE_URL")?, tokio_postgres::NoTls).await?;
    
    // Consultar usuário
    let row = client.query_opt(
        "SELECT id, password_hash FROM users WHERE email = $1",
        &[&body.email]
    ).await?;
    
    match row {
        Some(row) => {
            let hash: String = row.get(1);
            if bcrypt::verify(&body.password, &hash)? {
                let token = jsonwebtoken::encode(/* JWT payload */)?;
                Ok(Response::builder().status(200).body(serde_json::to_string(&LoginResponse { token, user_id: row.get(0) })?.into())?)
            } else {
                Ok(Response::builder().status(401).body("Invalid credentials".into())?)
            }
        }
        None => Ok(Response::builder().status(401).body("User not found".into())?)
    }
}