//! Testes de integração do servidor web: sobem o `Router` de verdade (sem
//! abrir socket algum) e disparam requisições HTTP contra ele via
//! `tower::ServiceExt::oneshot` -- é o jeito idiomático de testar um app
//! axum de ponta a ponta, exercitando roteamento + extractors + handlers
//! juntos, sem a lentidão/flakiness de subir um servidor de verdade.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use cofresenhas_rs::server::{build_router, db, AppState};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

fn test_app() -> Router {
    build_router(test_state())
}

fn test_state() -> AppState {
    let db_path = tempfile::NamedTempFile::new().unwrap().into_temp_path();
    let db_path_str = db_path.to_str().unwrap().to_string();
    // `into_temp_path` já desvincula o arquivo do guard de limpeza -- o
    // arquivo sobrevive até o processo de teste terminar, o que é o
    // suficiente aqui (cada teste usa seu próprio arquivo isolado).
    std::mem::forget(db_path);

    let pool = db::init_pool(&db_path_str).expect("falha ao inicializar o banco de teste");
    AppState::new(
        pool,
        "teste-secret".to_string(),
        "teste-encryption-secret".to_string(),
    )
}

async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(t) = token {
        builder = builder.header("Authorization", format!("Bearer {t}"));
    }
    let request_body = match body {
        Some(v) => Body::from(v.to_string()),
        None => Body::empty(),
    };
    let request = builder.body(request_body).unwrap();

    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json_body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, json_body)
}

async fn register(app: &Router, email: &str) -> String {
    let (status, body) = send(
        app,
        "POST",
        "/api/auth/register",
        None,
        Some(json!({ "nome": "Teste", "email": email, "senha": "senha123" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    body["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn register_and_login_roundtrip() {
    let app = test_app();
    let token = register(&app, "user@teste.com").await;
    assert!(!token.is_empty());

    let (status, body) = send(
        &app,
        "POST",
        "/api/auth/login",
        None,
        Some(json!({ "email": "user@teste.com", "senha": "senha123" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["token"].as_str().is_some());
}

#[tokio::test]
async fn login_with_wrong_password_is_unauthorized() {
    let app = test_app();
    register(&app, "wrongpass@teste.com").await;

    let (status, _) = send(
        &app,
        "POST",
        "/api/auth/login",
        None,
        Some(json!({ "email": "wrongpass@teste.com", "senha": "senha-errada" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn protected_route_without_token_is_unauthorized() {
    let app = test_app();
    let (status, _) = send(&app, "GET", "/api/senhas", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn senha_crud_roundtrip() {
    let app = test_app();
    let token = register(&app, "crud@teste.com").await;

    let (status, created) = send(
        &app,
        "POST",
        "/api/senhas",
        Some(&token),
        Some(json!({ "titulo": "GitHub", "login": "daniel", "senha": "segredo123" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(created["senha"], "segredo123");
    let id = created["id"].as_i64().unwrap();

    let (status, listed) = send(&app, "GET", "/api/senhas", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["senha"], "segredo123");

    let (status, updated) = send(
        &app,
        "PUT",
        &format!("/api/senhas/{id}"),
        Some(&token),
        Some(json!({ "titulo": "GitHub", "login": "daniel", "senha": "nova-senha" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["senha"], "nova-senha");

    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/senhas/{id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // deletar de novo confirma que já não existe mais
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/senhas/{id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn senha_de_um_usuario_nao_aparece_para_outro() {
    let app = test_app();
    let token_a = register(&app, "a@teste.com").await;
    let token_b = register(&app, "b@teste.com").await;

    let (_, created) = send(
        &app,
        "POST",
        "/api/senhas",
        Some(&token_a),
        Some(json!({ "titulo": "Privado", "login": "a", "senha": "x" })),
    )
    .await;
    let id = created["id"].as_i64().unwrap();

    // usuário B não consegue nem enxergar na própria lista...
    let (_, listed_b) = send(&app, "GET", "/api/senhas", Some(&token_b), None).await;
    assert!(listed_b.as_array().unwrap().is_empty());

    // ...nem alterar/apagar a senha de outro usuário pelo id.
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/senhas/{id}"),
        Some(&token_b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn import_json_skips_duplicates_on_second_run() {
    let app = test_app();
    let token = register(&app, "import@teste.com").await;

    let payload = json!([
        { "titulo": "A", "login": "a", "senha": "1" },
        { "titulo": "B", "login": "b", "senha": "2" },
    ]);

    let (status, first) = send(
        &app,
        "POST",
        "/api/senhas/import/json",
        Some(&token),
        Some(payload.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["imported"], 2);

    let (status, second) = send(
        &app,
        "POST",
        "/api/senhas/import/json",
        Some(&token),
        Some(payload),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second["imported"], 0);
    assert_eq!(second["skipped"], 2);
}

#[tokio::test]
async fn gerador_respeita_tamanho_pedido() {
    let app = test_app();
    let token = register(&app, "gerador@teste.com").await;

    let (status, body) = send(
        &app,
        "POST",
        "/api/gerador",
        Some(&token),
        Some(
            json!({ "tipo": "aleatorio", "tamanho": 20, "usarMaiusculas": true, "usarNumeros": true, "usarEspeciais": false }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["senha"].as_str().unwrap().chars().count(), 20);
    assert!(!body["senha"]
        .as_str()
        .unwrap()
        .chars()
        .any(|c| !c.is_alphanumeric()));
}

#[tokio::test]
async fn gerador_por_palavras_gera_frase_com_hifen() {
    let app = test_app();
    let token = register(&app, "gerador-palavras@teste.com").await;

    let (status, body) = send(
        &app,
        "POST",
        "/api/gerador",
        Some(&token),
        Some(json!({ "tipo": "palavras", "quantidade": 4, "capitalizar": true, "incluirNumero": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let senha = body["senha"].as_str().unwrap();
    let partes: Vec<&str> = senha.split('-').collect();
    // 4 palavras + 1 número no final = 5 pedaços separados por hífen
    assert_eq!(partes.len(), 5);
    assert!(partes[4].chars().all(|c| c.is_ascii_digit()));
}

#[tokio::test]
async fn listagem_filtra_por_busca_e_categoria_em_todas_as_paginas() {
    let app = test_app();
    let token = register(&app, "filtro@teste.com").await;

    // 15 itens: com pageSize=10 o "alvo" fica na página 2 quando não há filtro
    for i in 0..14 {
        send(
            &app,
            "POST",
            "/api/senhas",
            Some(&token),
            Some(json!({ "titulo": format!("Site {i}"), "login": "u", "senha": "x", "categoria": "Pessoal" })),
        )
        .await;
    }
    send(
        &app,
        "POST",
        "/api/senhas",
        Some(&token),
        Some(
            json!({ "titulo": "Banco 100%", "login": "conta", "senha": "x", "categoria": "Banco" }),
        ),
    )
    .await;

    let (_, sem_filtro) = send(
        &app,
        "GET",
        "/api/senhas?page=1&pageSize=10",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(sem_filtro["totalCount"], 15);
    assert_eq!(sem_filtro["totalPages"], 2);

    let (_, por_busca) = send(
        &app,
        "GET",
        "/api/senhas?page=1&pageSize=10&q=banco",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(por_busca["totalCount"], 1);
    assert_eq!(por_busca["items"][0]["titulo"], "Banco 100%");

    let (_, por_categoria) = send(
        &app,
        "GET",
        "/api/senhas?page=1&pageSize=10&categoria=Banco",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(por_categoria["totalCount"], 1);

    // "%" é texto literal, não curinga: só o item com "100%" casa
    let (_, curinga) = send(
        &app,
        "GET",
        "/api/senhas?page=1&pageSize=10&q=%25",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(curinga["totalCount"], 1);
}

async fn login(app: &Router, email: &str, senha: &str, totp: Option<&str>) -> (StatusCode, Value) {
    send(
        app,
        "POST",
        "/api/auth/login",
        None,
        Some(json!({ "email": email, "senha": senha, "totpCode": totp })),
    )
    .await
}

#[tokio::test]
async fn login_bloqueia_apos_varias_falhas_mesmo_com_senha_certa() {
    let app = test_app();
    register(&app, "forca@teste.com").await;

    for _ in 0..5 {
        let (status, _) = login(&app, "forca@teste.com", "errada", None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, _) = login(&app, "forca@teste.com", "senha123", None).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn usuario_inexistente_e_senha_errada_respondem_igual() {
    let app = test_app();
    register(&app, "existe@teste.com").await;
    let a = login(&app, "existe@teste.com", "errada", None).await;
    let b = login(&app, "naoexiste@teste.com", "errada", None).await;
    assert_eq!(a, b);
}

#[tokio::test]
async fn logout_invalida_o_token() {
    let app = test_app();
    let token = register(&app, "logout@teste.com").await;
    let (status, _) = send(&app, "GET", "/api/senhas", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = send(&app, "POST", "/api/auth/logout", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(&app, "GET", "/api/senhas", Some(&token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Novo login gera token válido.
    let (_, body) = login(&app, "logout@teste.com", "senha123", None).await;
    let novo = body["token"].as_str().unwrap();
    let (status, _) = send(&app, "GET", "/api/senhas", Some(novo), None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn codigo_de_recuperacao_do_2fa_entra_uma_unica_vez() {
    let app = test_app();
    let token = register(&app, "rec@teste.com").await;

    let (status, setup) = send(&app, "POST", "/api/auth/2fa/setup", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    let codigos = setup["codigosRecuperacao"].as_array().unwrap();
    assert_eq!(codigos.len(), 10);
    let codigo = codigos[0].as_str().unwrap().to_string();

    // Ativa o 2FA com um TOTP gerado a partir do segredo.
    let secret = setup["secret"].as_str().unwrap();
    let totp = totp_rs::TOTP::new(
        totp_rs::Algorithm::SHA1,
        6,
        1,
        30,
        totp_rs::Secret::Encoded(secret.to_string())
            .to_bytes()
            .unwrap(),
        None,
        "x".into(),
    )
    .unwrap();
    let (status, _) = send(
        &app,
        "POST",
        "/api/auth/2fa/verify",
        Some(&token),
        Some(json!({ "code": totp.generate_current().unwrap() })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (_, body) = login(&app, "rec@teste.com", "senha123", None).await;
    assert_eq!(body["twoFactorRequired"], true);

    let (status, body) = login(&app, "rec@teste.com", "senha123", Some(&codigo)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["token"].as_str().is_some());

    // O mesmo código não funciona de novo.
    let (status, _) = login(&app, "rec@teste.com", "senha123", Some(&codigo)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn listagem_por_host_devolve_so_as_credenciais_do_site() {
    let app = test_app();
    let token = register(&app, "host@teste.com").await;
    for (titulo, url, senha) in [
        ("Banco", "https://banco.com", "s-banco"),
        ("Outro", "https://outro.com", "s-outro"),
        ("Evil", "https://banco.com.evil.net", "s-evil"),
    ] {
        send(
            &app,
            "POST",
            "/api/senhas",
            Some(&token),
            Some(json!({ "titulo": titulo, "login": "u", "senha": senha, "url": url })),
        )
        .await;
    }

    let (_, lista) = send(
        &app,
        "GET",
        "/api/senhas?host=www.banco.com",
        Some(&token),
        None,
    )
    .await;
    let lista = lista.as_array().unwrap();
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0]["senha"], "s-banco");

    let (_, lista) = send(
        &app,
        "GET",
        "/api/senhas?host=banco.com.evil.net",
        Some(&token),
        None,
    )
    .await;
    let lista = lista.as_array().unwrap();
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0]["titulo"], "Evil");
}

#[tokio::test]
async fn limite_por_ip_vale_para_e_mails_diferentes() {
    let app = test_app();
    for i in 0..5 {
        let req = Request::builder()
            .method("POST")
            .uri("/api/auth/login")
            .header("content-type", "application/json")
            .header("x-forwarded-for", "203.0.113.7")
            .body(Body::from(
                json!({ "email": format!("alvo{i}@teste.com"), "senha": "x" }).to_string(),
            ))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }
    // Sexta tentativa, e-mail novo, mesmo IP: bloqueada.
    let req = Request::builder()
        .method("POST")
        .uri("/api/auth/login")
        .header("content-type", "application/json")
        .header("x-forwarded-for", "203.0.113.7")
        .body(Body::from(
            json!({ "email": "outro@teste.com", "senha": "x" }).to_string(),
        ))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);

    // Outro IP não é afetado.
    let (status, _) = login(&app, "outro@teste.com", "x", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn cadastro_fechado_recusa_conta_nova() {
    let mut state = test_state();
    state.registro_aberto = false;
    let app = build_router(state);
    let (status, _) = send(
        &app,
        "POST",
        "/api/auth/register",
        None,
        Some(json!({ "nome": "x", "email": "x@teste.com", "senha": "senha-longa-123" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
