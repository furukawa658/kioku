function notificationTimeout(vscode) {
  return vscode.workspace.getConfiguration('kioku').get('notificationTimeout', 5000);
}

function showTimedMessage(vscode, kind, message, ...actions) {
  const show = vscode.window[kind];
  if (typeof show !== 'function') return Promise.resolve(undefined);

  const timeout = notificationTimeout(vscode);
  const messagePromise = Promise.resolve(show.call(vscode.window, message, ...actions));
  if (timeout <= 0) return messagePromise;

  const timer = setTimeout(() => {
    vscode.commands?.executeCommand?.('notifications.hideToasts');
  }, timeout);

  return messagePromise.finally(() => clearTimeout(timer));
}

module.exports = { notificationTimeout, showTimedMessage };
