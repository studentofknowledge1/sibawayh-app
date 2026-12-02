import { expect, test } from "@playwright/test";
import { KTB, untilReady } from "./ready";

// The API through the loopback server, as another program on 127.0.0.1 sees it

test.beforeAll(async ({ request }) => untilReady(request));

test("an item by its UUID, never a row number", async ({ request }) => {
  const res = await request.get(`/v1/items/${KTB}`);
  expect(res.status()).toBe(200);
  const body = await res.json();
  expect(body.id).toBe(KTB);
  expect(String(body.display).normalize("NFC")).toBe("كتب".normalize("NFC"));
  expect(Object.values(body).some((v) => typeof v === "number")).toBe(false);
});

test("every failure is JSON {error, message}: unknown id, route, method", async ({ request }) => {
  for (const [res, status, error] of [
    [await request.get("/v1/items/00000000-0000-0000-0000-000000000000"), 404, "not_found"],
    [await request.get("/v1/items/%D9%83%D8%AA%D8%A8"), 400, "bad_request"],
    [await request.get("/v1/nowhere"), 404, "not_found"],
    [await request.delete("/v1/status", { headers: { "Content-Type": "application/json" } }), 405, "method_not_allowed"],
  ] as const) {
    expect(res.status(), res.url()).toBe(status);
    expect(res.headers()["content-type"]).toBe("application/json");
    const body = await res.json();
    expect(body.error).toBe(error);
    expect(typeof body.message).toBe("string");
  }
});

test("another Host is refused; no CORS header is sent", async ({ request }) => {
  const evil = await request.get("/v1/status", { headers: { Host: "evil.example" } });
  expect(evil.status()).toBe(403);
  expect((await evil.json()).error).toBe("forbidden_host");
  const res = await request.get("/v1/status", { headers: { Origin: "https://evil.example" } });
  expect(res.status()).toBe(200);
  expect(Object.keys(res.headers()).filter((h) => h.startsWith("access-control-"))).toEqual([]);
  const preflight = await request.fetch("/v1/settings", {
    method: "OPTIONS",
    headers: { Origin: "https://evil.example", "Access-Control-Request-Method": "POST" },
  });
  expect(Object.keys(preflight.headers()).filter((h) => h.startsWith("access-control-"))).toEqual([]);
});

test("a write that is not JSON is refused, a form post included", async ({ request }) => {
  const form = await request.post("/v1/settings", { form: { loopback: "off" } });
  expect(form.status()).toBe(415);
  const text = await request.post("/v1/settings", { headers: { "Content-Type": "text/plain" }, data: "{}" });
  expect(text.status()).toBe(415);
  const json = await request.post("/v1/settings", { data: {} });
  expect(json.status()).toBe(200);
});

test("a web page cannot read the API across origins", async ({ page, baseURL }) => {
  // a page of another origin (served by the test itself, not the API) fetches the API in the browser
  await page.route("http://evil.example/", (route) =>
    route.fulfill({ contentType: "text/html", body: "<!doctype html><title>evil</title>" }),
  );
  await page.goto("http://evil.example/");
  const read = await page.evaluate(async (api) => {
    try {
      const r = await fetch(`${api}/v1/settings`);
      return `read ${r.status}`;
    } catch {
      return "refused";
    }
  }, baseURL);
  expect(read).toBe("refused");
});
