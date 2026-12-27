# Public Render demo

The UI and Rust API share one HTTPS origin. `SELMEM_PUBLIC_DEMO=true` enables
anonymous browser sessions and ignores `SELMEM_TOKEN`. Each visitor gets a separate
memory, conversation, profile and LLM configuration. The server supplies a random
HttpOnly, SameSite=Strict cookie. Render HTTPS responses also set Secure. The UI
also stores the server-issued session ID in localStorage and sends it in
`X-Selmem-Session`, so returning visitors reconnect to the same memory space.
There is no visitor account or shared token to enter.

## Update an existing Render deployment

1. Apply and push this patch to `main`.
2. In Render → your service → Environment, add `SELMEM_PUBLIC_DEMO=true`.
3. Delete `SELMEM_TOKEN`. Removing it from render.yaml alone may leave an existing
   environment variable in place. Public demo mode ignores it even if it remains.
4. Remove server provider keys (`SELMEM_API_KEY`) and external narrator/scorer/embedder
   configuration from this demo. Visitors' LLM configuration never inherits them.
5. Save, redeploy, then reload the UI. Test with two separate browser profiles or a
   normal window and an incognito window. Each must have an independent empty book.

For a new deployment, create a Render Blueprint from `jbsalles/Selmem`, branch
`main`, and `render.yaml`. Confirm the Free plan. Later pushes deploy after CI passes.

## Visitors

The entity starts as Claire. Select Grok or Gpt, enter your own provider API key,
and click Save LLM. Chat requires an LLM and a key; there is no rules option in the UI.
Your key is sent over HTTPS to this server, kept in your session's RAM, and forwarded
only to the selected provider. It is not written to a server database, exposed by
GET /llm, or inherited by another session. The browser saves provider keys and
profile options in localStorage and restores them on reload or after session expiry.
Use Forget key to remove the selected provider's saved key. Switching providers
restores that provider's own saved key, if present.
The public demo restricts endpoints to the built-in OpenAI and xAI URLs.

Memory spaces expire 24 hours after creation, even with continued activity. A
background cleanup drops expired sessions within a minute; expired spaces cannot
be accessed. All sessions also disappear when the
server restarts/redeploys/sleeps. At most 64 sessions are retained. If full, new visitors
must retry after sessions expire. Tabs in one browser profile share a session.
An expired session starts a new empty memory and restores the saved configuration.
The header warning explains daily memory clearing and early loss on server restarts.
This is a temporary demo, unsuitable for durable experiments.

## Local check

```bash
docker build -t selmem-demo .
docker run --rm -p 10000:10000 -e SELMEM_PUBLIC_DEMO=true selmem-demo
```

Open http://localhost:10000. No shared token is required.
The default daemon mode remains a single instance with optional SELMEM_TOKEN auth;
only public demo mode enables visitor isolation.

Render Free sleeps after 15 minutes idle. Waking can take about a minute.
Provider API charges are billed to the visitor's key, independently of hosting.
References: https://render.com/docs/free and https://render.com/docs/blueprint-spec

## Claire's memory profile

Open **Options → Memory profile**. New sessions use Adaptive. Minimal pauses the automatic creative mechanisms. Experimental exposes individual switches. The browser restores the chosen profile alongside other settings after expiry. Each new session starts with an empty memory. A deep night reports its extra cycle and retained idea count when incubation ran.

`GET /profile` returns `memory_profile` and a boolean `mechanisms` map. Send `{"memory_profile":"adaptive"}` or `{"memory_profile":"minimal"}` to `POST /profile` to choose a preset. For a partial update, send e.g. `{"memory_profile":"experimental","mechanisms":{"reactivate":false}}`. Unknown names, invalid types and conflicting preset overrides are rejected. The chat endpoint supplies no action feedback. See [memory profiles](../docs/CREATIVE_DYNAMICS.md#automatic-memory-profiles).
