use http_body_util::BodyExt;
use jsonwebtoken::{encode, EncodingKey, Header};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_postgres_rustls::MakeRustlsConnect;
use vercel_runtime::{run, service_fn, Error, Request};

#[derive(Deserialize)]
struct RegisterRequest {
    email: String,
    password: String,
}

#[derive(Serialize)]
struct RegisterResponse {
    token: String,
    user_id: i32,
}

#[derive(Serialize, Deserialize)]
struct Claims {
    sub: String,
    exp: usize,
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    let service = service_fn(handler);
    run(service).await
}

async fn handler(req: Request) -> Result<Value, Error> {
    if req.method() != "POST" {
        return Ok(json!({ "error": "Method not allowed" }));
    }

    let body_bytes = req.into_body().collect().await?.to_bytes();
    let body: RegisterRequest = match serde_json::from_slice(&body_bytes) {
        Ok(v) => v,
        Err(_) => return Ok(json!({ "error": "Invalid JSON" })),
    };

    if body.email.trim().is_empty() || !body.email.contains('@') {
        return Ok(json!({ "error": "Invalid email" }));
    }
    if body.password.len() < 6 {
        return Ok(json!({ "error": "Password must be at least 6 characters" }));
    }

    // 连接 Neon（rustls + webpki-roots）
    let conn_str = std::env::var("DATABASE_URL")?;

    let mut root_store = rustls::RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    let tls_config = rustls::ClientConfig::builder()
        .with_root_certificates(root_store)
        .with_no_client_auth();

    let connector = MakeRustlsConnect::new(tls_config);

    let (client, connection) = tokio_postgres::connect(&conn_str, connector).await?;
    tokio::spawn(async move {
        if let Err(e) = connection.await {
            eprintln!("connection error: {}", e);
        }
    });

    // 检查邮箱是否已存在
    let existing = client
        .query_opt("SELECT id FROM users WHERE email = $1", &[&body.email])
        .await?;
    if existing.is_some() {
        return Ok(json!({ "error": "Email already registered" }));
    }

    // 哈希密码
    let hash = bcrypt::hash(&body.password, bcrypt::DEFAULT_COST)?;

    // 插入用户
    let row = client
        .query_one(
            "INSERT INTO users (email, password_hash) VALUES ($1, $2) RETURNING id",
            &[&body.email, &hash],
        )
        .await?;
    let user_id: i32 = row.get(0);

    // 生成 JWT
    let secret = std::env::var("JWT_SECRET")?;
    let exp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as usize
        + 60 * 60 * 24 * 7;

    let claims = Claims {
        sub: user_id.to_string(),
        exp,
    };

    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_ref()),
    )?;

    Ok(json!(RegisterResponse { token, user_id }))
}