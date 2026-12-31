import re

from sphinx.locale import _ as translate
from sphinx.search.zh import SearchChinese

project = "pTermini"
release = version = "1.0.0"
language = "en"
root_doc = "index"

html_theme = "sphinx_rtd_theme"
html_title = f"{project} {release}"
html_use_index = False
html_show_sourcelink = False
html_copy_source = False
html_show_copyright = False
html_show_sphinx = False
html_show_search_summary = False
templates_path = ["templates"]
html_static_path = ["static"]
html_css_files = ["reading.css"]
html_js_files = ["navigation.js"]
html_theme_options = {
    "navigation_depth": 3,
    "collapse_navigation": True,
    "style_nav_header_background": "#183d5c",
}


class OfflineChinese(SearchChinese):
    lang = "zh_CN"
    js_splitter_code = """
    var splitQuery = function (input) {
      const words = input.match(/[A-Za-z0-9_]+|[一-鿿]+/g) || [];
      return words.flatMap(function (word) {
        if (!/[一-鿿]/.test(word) || word.length === 1) return [word];
        return Array.from(word.slice(1), function (_, index) { return word.slice(index,index+2); });
      });
    };
    """

    def split(self, text):
        words = self.latin1_letters.findall(text)
        self.latin_terms.update(words)
        for group in re.findall("[一-鿿]+", text):
            words.extend(group)
            words.extend(group[index:index + 2] for index in range(len(group) - 1))
        return words

    def word_filter(self, word):
        return bool(re.fullmatch("[一-鿿]", word)) or super().word_filter(word)


def localize(app, pagename, templatename, context, doctree):
    context["script_files"] = [
        script for script in context["script_files"]
        if not str(getattr(script, "filename", script)).endswith("sphinx_highlight.js")
    ]
    context["zh"] = app.config.language == "zh_CN"
    if not context["zh"]:
        return
    if "body" in context:
        context["body"] = context["body"].replace(
            'title="Link to this heading"', 'title="此标题的链接"'
        ).replace('title="Link to this image"', 'title="此图片的链接"')
    labels = {
        "Previous": "上一页",
        "Next": "下一页",
        "Search": "搜索",
        "Search docs": "搜索文档",
        "Home": "首页",
        "Navigation menu": "文档导航",
        "Mobile navigation menu": "移动端导航",
        "Footer": "页脚",
    }
    context["_"] = lambda text: labels.get(text) or translate(text)


def setup(app):
    app.add_search_language(OfflineChinese)
    app.connect("html-page-context", localize)
