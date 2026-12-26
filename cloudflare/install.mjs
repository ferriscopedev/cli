const installerBase = 'https://raw.githubusercontent.com/ferriscopedev/cli/main/scripts';
const installers = {
  '/': 'install.sh',
  '/install.sh': 'install.sh',
  '/install.ps1': 'install.ps1',
};

export default {
  async fetch(request) {
    if (request.method !== 'GET' && request.method !== 'HEAD') {
      return new Response('Method not allowed', {
        status: 405,
        headers: { Allow: 'GET, HEAD' },
      });
    }

    const { pathname } = new URL(request.url);
    const installer = installers[pathname];
    if (!installer) {
      return new Response('Not found', { status: 404 });
    }

    const response = await fetch(`${installerBase}/${installer}`, {
      method: request.method,
    });
    if (!response.ok) {
      return new Response('Installer unavailable', { status: 502 });
    }

    const headers = new Headers(response.headers);
    headers.set('Content-Type', 'text/plain; charset=utf-8');
    headers.set('Cache-Control', 'public, max-age=300');
    headers.set('X-Content-Type-Options', 'nosniff');

    return new Response(response.body, {
      status: response.status,
      statusText: response.statusText,
      headers,
    });
  },
};
