(() => {
  const vscode = acquireVsCodeApi();
  const byId = id => document.getElementById(id);
  let sequence = 0;
  let selected = null;
  let current = [];

  const request = (type, payload = {}) => {
    const requestId = ++sequence;
    document.body.classList.add('loading');
    byId('status').textContent = type === 'search' ? 'Searching Markdown' : 'Refreshing memory';
    vscode.postMessage({ type, requestId, ...payload });
  };

  const render = lessons => {
    current = lessons || [];
    byId('results').replaceChildren();
    byId('empty').hidden = current.length > 0;
    byId('result-count').textContent = `${current.length} lesson${current.length === 1 ? '' : 's'}`;
    current.forEach((lesson, index) => {
      const item = document.createElement('li');
      item.className = 'result';
      item.tabIndex = 0;
      item.dataset.index = String(index);
      item.setAttribute('aria-current', String(selected?.meta.id === lesson.meta.id));
      const title = document.createElement('span');
      title.className = 'result-title';
      title.textContent = lesson.title;
      const meta = document.createElement('span');
      meta.className = 'result-meta';
      const outcome = document.createElement('span');
      outcome.className = 'outcome';
      outcome.textContent = lesson.meta.outcome;
      meta.append(outcome, document.createTextNode(`${lesson.meta.scope} · ${lesson.meta.created_at.slice(0, 10)}`));
      item.append(title, meta);
      item.addEventListener('click', () => showDetail(index));
      item.addEventListener('keydown', event => {
        if (event.key === 'Enter' || event.key === ' ') {
          event.preventDefault();
          showDetail(index);
        }
      });
      byId('results').append(item);
    });
    if (selected && !current.some(lesson => lesson.meta.id === selected.meta.id)) hideDetail();
  };

  const showDetail = index => {
    selected = current[index];
    byId('detail').hidden = false;
    byId('scope').textContent = selected.meta.scope;
    byId('detail-title').textContent = selected.title;
    byId('cause').textContent = selected.cause || 'No cause recorded.';
    byId('lesson').textContent = selected.lesson;
    const hasEvidence = Boolean(selected.evidence?.trim());
    byId('evidence-heading').hidden = !hasEvidence;
    byId('evidence').hidden = !hasEvidence;
    byId('evidence').textContent = hasEvidence ? selected.evidence : '';
    byId('archive-reason').value = '';
    byId('files').replaceChildren(...selected.meta.files.map(file => {
      const token = document.createElement('span');
      token.className = 'token';
      token.textContent = file;
      return token;
    }));
    byId('results').querySelectorAll('.result').forEach((item, itemIndex) => item.setAttribute('aria-current', String(itemIndex === index)));
  };

  const hideDetail = () => {
    selected = null;
    byId('detail').hidden = true;
    byId('results').querySelectorAll('.result').forEach(item => item.setAttribute('aria-current', 'false'));
  };

  byId('search-form').addEventListener('submit', event => {
    event.preventDefault();
    const query = byId('query').value.trim();
    if (query) request('search', { query }); else request('list');
  });
  byId('refresh').addEventListener('click', () => request('list'));
  byId('close-detail').addEventListener('click', hideDetail);
  byId('open-file').addEventListener('click', () => {
    if (selected) request('open', { directory: selected.directory, rel_path: selected.rel_path });
  });
  byId('archive').addEventListener('click', () => {
    if (!selected) return;
    const reason = byId('archive-reason').value.trim();
    if (!reason) {
      byId('archive-reason').focus();
      return;
    }
    request('invalidate', { id: selected.meta.id, directory: selected.directory, reason });
  });

  window.addEventListener('message', event => {
    const message = event.data;
    document.body.classList.remove('loading');
    if (message.error) {
      byId('status').textContent = message.error;
      return;
    }
    if (message.type === 'list' || message.type === 'search') {
      byId('status').textContent = 'Ready';
      render(message.data);
    } else if (message.type === 'invalidate') {
      byId('status').textContent = 'Lesson archived';
      hideDetail();
      request('list');
    } else if (message.type === 'open') {
      byId('status').textContent = 'Opened in editor';
    }
  });

  request('list');
})();
