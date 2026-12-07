function resolveNotificationLanguage(vscode) {
  const configured = String(vscode.workspace.getConfiguration('kioku').get('language', 'auto')).toLowerCase();
  if (['en', 'ja', 'zh', 'es'].includes(configured)) return configured;
  const uiLanguage = String(vscode.env?.language || 'en').toLowerCase();
  if (uiLanguage === 'ja' || uiLanguage.startsWith('ja-')) return 'ja';
  if (uiLanguage === 'zh' || uiLanguage.startsWith('zh-')) return 'zh';
  if (uiLanguage === 'es' || uiLanguage.startsWith('es-')) return 'es';
  return 'en';
}

function notificationMessages(language) {
  const messages = {
    en: {
      configurationCopied: 'Kioku MCP configuration copied.',
      savedLesson: title => `Kioku saved the terminal recovery lesson: ${title}`,
      priorLesson: title => `Kioku has a prior lesson for this failure: ${title}`,
      open: 'Open',
      undo: 'Undo',
      askCopilot: 'Ask Copilot',
      openLesson: 'Open lesson',
    },
    ja: {
      configurationCopied: 'Kioku MCP構成をクリップボードにコピーしました。',
      savedLesson: title => `Kioku: 「${title}」を自動記憶しました。`,
      priorLesson: title => `Kiokuにこのエラーの過去の教訓があります: ${title}`,
      open: '開く',
      undo: '元に戻す',
      askCopilot: 'Copilotに相談',
      openLesson: '教訓を開く',
    },
    zh: {
      configurationCopied: '已复制 Kioku MCP 配置。',
      savedLesson: title => `Kioku 已自动保存终端恢复经验：${title}`,
      priorLesson: title => `Kioku 有关于此故障的既有经验：${title}`,
      open: '打开',
      undo: '撤销',
      askCopilot: '询问 Copilot',
      openLesson: '打开经验',
    },
    es: {
      configurationCopied: 'Se copió la configuración MCP de Kioku.',
      savedLesson: title => `Kioku guardó la lección de recuperación del terminal: ${title}`,
      priorLesson: title => `Kioku tiene una lección anterior para este error: ${title}`,
      open: 'Abrir',
      undo: 'Deshacer',
      askCopilot: 'Preguntar a Copilot',
      openLesson: 'Abrir lección',
    },
  };
  return messages[language] || messages.en;
}

module.exports = { notificationMessages, resolveNotificationLanguage };
