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
      configurationCopied: 'Fixstash MCP configuration copied.',
      seedCompleted: (seeded, skipped) => `Fixstash added ${seeded} lessons from Git history and skipped ${skipped}.`,
      seedUnavailable: 'Fixstash could not find an eligible Git history. Open a workspace with fix commits and try again.',
      savedLesson: title => `Fixstash saved the terminal recovery lesson: ${title}`,
      priorLesson: title => `Fixstash has a prior lesson for this failure: ${title}`,
      open: 'Open',
      undo: 'Undo',
      askCopilot: 'Ask Copilot',
      openLesson: 'Open lesson',
    },
    ja: {
      configurationCopied: 'Fixstash MCP構成をクリップボードにコピーしました。',
      seedCompleted: (seeded, skipped) => `FixstashがGit履歴から${seeded}件の教訓を追加し、${skipped}件をスキップしました。`,
      seedUnavailable: 'Fixstashが利用できるGit履歴を見つけられませんでした。修正コミットがあるワークスペースを開いて再実行してください。',
      savedLesson: title => `Fixstash: 「${title}」を自動記憶しました。`,
      priorLesson: title => `Fixstashにこのエラーの過去の教訓があります: ${title}`,
      open: '開く',
      undo: '元に戻す',
      askCopilot: 'Copilotに相談',
      openLesson: '教訓を開く',
    },
    zh: {
      configurationCopied: '已复制 Fixstash MCP 配置。',
      seedCompleted: (seeded, skipped) => `Fixstash 从 Git 历史添加了 ${seeded} 条经验，并跳过了 ${skipped} 条。`,
      seedUnavailable: 'Fixstash 未找到可用的 Git 历史。请打开包含修复提交的工作区后重试。',
      savedLesson: title => `Fixstash 已自动保存终端恢复经验：${title}`,
      priorLesson: title => `Fixstash 有关于此故障的既有经验：${title}`,
      open: '打开',
      undo: '撤销',
      askCopilot: '询问 Copilot',
      openLesson: '打开经验',
    },
    es: {
      configurationCopied: 'Se copió la configuración MCP de Fixstash.',
      seedCompleted: (seeded, skipped) => `Fixstash añadió ${seeded} lecciones del historial de Git y omitió ${skipped}.`,
      seedUnavailable: 'Fixstash no encontró un historial de Git apto. Abre un espacio de trabajo con commits de corrección e inténtalo de nuevo.',
      savedLesson: title => `Fixstash guardó la lección de recuperación del terminal: ${title}`,
      priorLesson: title => `Fixstash tiene una lección anterior para este error: ${title}`,
      open: 'Abrir',
      undo: 'Deshacer',
      askCopilot: 'Preguntar a Copilot',
      openLesson: 'Abrir lección',
    },
  };
  return messages[language] || messages.en;
}

module.exports = { notificationMessages, resolveNotificationLanguage };
