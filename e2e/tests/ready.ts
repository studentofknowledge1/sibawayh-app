import { expect, type APIRequestContext } from "@playwright/test";

/** The first-run build of the test db is over: the API serves the lexicon. */
export async function untilReady(request: APIRequestContext): Promise<void> {
  await expect
    .poll(async () => (await (await request.get("/v1/status")).json()).state, { timeout: 120_000 })
    .toBe("ready");
}

/** The item كتب, root (its UUID v5; the same in crates/sibawayh-db/src/keys.rs). */
export const KTB = "d5d1d200-721d-531f-bbb3-e41a2cd97160";
