const SPHINX_HIGHLIGHT_ENABLED = false;
if (document.documentElement.lang === 'zh-CN') {
  const resultMessage = '找到 ${resultCount} 条结果。';
  Documentation.TRANSLATIONS['Search finished, found one page matching the search query.'] = [resultMessage, resultMessage];
  Documentation.TRANSLATIONS["Your search did not match any documents. Please make sure that all words are spelled correctly and that you've selected enough categories."] = '没有匹配的文档，请尝试其他关键词。';
}

document.addEventListener('DOMContentLoaded', () => {
  for (const form of document.querySelectorAll('form[method=get]')) {
    if (!form.elements.namedItem('q')) continue;
    form.addEventListener('submit', event => {
      event.preventDefault();
      const url = new URL('search.html', location.href);
      url.searchParams.set('q', form.elements.namedItem('q').value.trim());
      location.assign(url.href);
    });
  }
  if (location.pathname.endsWith('/search.html')) {
    for (const link of document.querySelectorAll('.languages a')) {
      link.search = location.search;
    }
  }
});
