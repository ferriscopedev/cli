const upstreamOrigin = 'https://ferriscopedev.github.io';
const publicOrigin = 'https://ferriscope.dev';

export default {
  async fetch(request) {
    const url = new URL(request.url);
    if (url.pathname !== '/cli' && !url.pathname.startsWith('/cli/')) {
      return new Response('Not found', { status: 404 });
    }

    url.protocol = 'https:';
    url.hostname = 'ferriscopedev.github.io';
    url.port = '';

    const upstreamRequest = new Request(url, request);
    const response = await fetch(upstreamRequest, { redirect: 'manual' });
    const headers = new Headers(response.headers);
    const location = headers.get('Location');

    if (location) {
      const redirect = new URL(location, upstreamOrigin);
      if (redirect.origin === upstreamOrigin) {
        headers.set('Location', `${publicOrigin}${redirect.pathname}${redirect.search}${redirect.hash}`);
      }
    }

    return new Response(response.body, {
      status: response.status,
      statusText: response.statusText,
      headers,
    });
  },
};
