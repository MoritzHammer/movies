// Ein Weg zum Server: JSON, deutsche Fehlermeldungen, abgelaufene Sitzung als Ereignis.
export class ApiError extends Error {
  constructor(message, status, data = {}) { super(message); this.status = status; this.data = data; }
}

async function request(method, url, body, { signal } = {}) {
  const opts = { method, signal, credentials: 'same-origin', headers: {} };
  if (body instanceof FormData || body instanceof Blob) opts.body = body;
  else if (body !== undefined) { opts.body = JSON.stringify(body); opts.headers['Content-Type'] = 'application/json'; }

  let res;
  try {
    res = await fetch(url, opts);
  } catch (err) {
    if (err.name === 'AbortError') throw err;
    throw new ApiError('Der Server ist gerade nicht erreichbar.', 0);
  }
  if (res.status === 204) return null;
  const isJson = (res.headers.get('content-type') || '').includes('application/json');
  const data = isJson ? await res.json() : null;
  if (res.ok && isJson) return data;
  if (res.status === 401) dispatchEvent(new CustomEvent('kit:unauthorized'));
  const fallback = {
    401: 'Sitzung abgelaufen. Bitte neu anmelden.',
    413: 'Die Datei ist zu groß.',
    502: 'Der Server antwortet gerade nicht.',
    504: 'Der Server hat zu lange gebraucht.',
  }[res.status] || (res.ok ? 'Unerwartete Antwort vom Server.' : `Anfrage fehlgeschlagen (Status ${res.status}).`);
  throw new ApiError(data?.message || fallback, res.status, data || {});
}

export const api = {
  get: (url, opts) => request('GET', url, undefined, opts),
  post: (url, body = {}, opts) => request('POST', url, body, opts),
  put: (url, body = {}, opts) => request('PUT', url, body, opts),
  del: (url, opts) => request('DELETE', url, undefined, opts),
};
