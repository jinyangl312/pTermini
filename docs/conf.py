project = "pTermini"
language = "en"
root_doc = "index"

html_theme = "sphinx_rtd_theme"
html_title = "pTermini documentation / pTermini 文档"
html_use_index = False
html_show_sourcelink = False
html_copy_source = False
html_show_copyright = False
html_show_sphinx = False


def bilingual_navigation(app, pagename, templatename, context, doctree):
    labels = {
        "Previous": "Previous / 上一页",
        "Next": "Next / 下一页",
        "Search": "Search / 搜索",
        "Search docs": "Search docs / 搜索文档",
        "Search Results": "Search results / 搜索结果",
    }
    context["_"] = lambda text: labels.get(text, text)
    if pagename == root_doc:
        context["docstitle"] = ""


def setup(app):
    app.connect("html-page-context", bilingual_navigation)
