import init from "/matinee_web.js";

// The WASM client displays API error bodies as text. Keep nginx error
// pages out of the UI without replaying a possibly completed sign-in.
const fetchFromServer = window.fetch.bind(window);
window.fetch = async (input, options) => {
  const response = await fetchFromServer(input, options);
  if (response.status < 500 || !/^text\/html\b/i.test(response.headers.get("content-type") || "")) {
    return response;
  }
  const url = new URL(input instanceof Request ? input.url : input, location.href);
  if (url.origin !== location.origin || !url.pathname.startsWith("/api/")) {
    return response;
  }
  return new Response("Matinee is temporarily unavailable. Try again in a few seconds.", {
    status: response.status,
    statusText: response.statusText,
  });
};

init();
