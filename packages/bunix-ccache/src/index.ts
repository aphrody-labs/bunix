// ccache remote storage on R2, for the `ccache-storage-https` helper (github.com/ccache/ccache-storage-http-go):
// GET and HEAD answer 200 or 404, PUT stores the body (the helper always sends Content-Length), DELETE removes.

// The helper hex-encodes the key; its default layout (`subdirs`) splits off the first two digits as a directory.
const KEY = /^[0-9a-f]{2}\/[0-9a-f]+$/;
// The bucket is the build cache shared with sccache, which writes under `rust/`.
const PREFIX = "ccache/";

async function authorized(request: Request, token: string): Promise<boolean> {
  const header = request.headers.get("authorization") ?? "";
  const encoder = new TextEncoder();
  // Hashing first gives both sides the same length, so the comparison leaks neither the token nor its length.
  const [provided, expected] = await Promise.all([
    crypto.subtle.digest("SHA-256", encoder.encode(header)),
    crypto.subtle.digest("SHA-256", encoder.encode(`Bearer ${token}`)),
  ]);
  return crypto.subtle.timingSafeEqual(provided, expected);
}

export default {
  async fetch(request, env): Promise<Response> {
    if (!(await authorized(request, env.CCACHE_TOKEN))) return new Response(null, { status: 401 });
    const path = new URL(request.url).pathname.slice(1);
    if (!KEY.test(path)) return new Response(null, { status: 400 });
    const key = PREFIX + path;

    switch (request.method) {
      case "GET": {
        const object = await env.CACHE.get(key);
        if (object === null) return new Response(null, { status: 404 });
        return new Response(object.body, { headers: { "content-length": String(object.size) } });
      }
      case "HEAD":
        return new Response(null, { status: (await env.CACHE.head(key)) === null ? 404 : 200 });
      case "PUT":
        if (request.body === null || request.headers.get("content-length") === null) {
          return new Response(null, { status: 411 });
        }
        await env.CACHE.put(key, request.body);
        return new Response(null, { status: 201 });
      case "DELETE":
        await env.CACHE.delete(key);
        return new Response(null, { status: 204 });
      default:
        return new Response(null, { status: 405, headers: { allow: "GET, HEAD, PUT, DELETE" } });
    }
  },
} satisfies ExportedHandler<Env>;
