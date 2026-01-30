use axum::response::Html;

pub async fn oauth_landing() -> Html<&'static str> {
    Html(
        "<!doctype html>
<html lang=\"en\">
  <head>
    <meta charset=\"utf-8\" />
    <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />
    <title>Dana OAuth Check</title>
  </head>
  <body>
    <h1>Dana OAuth Check</h1>
    <p>This temporary page starts the GitHub OAuth flow.</p>
    <p><a href=\"/v1/oauth/github/start\">Login with GitHub</a></p>
    <p>After login, the callback returns your user JSON.</p>
  </body>
</html>\n",
    )
}
