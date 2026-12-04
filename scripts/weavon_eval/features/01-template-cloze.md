---
geometry: margin=1in
output: pdf_document
documentclass: extarticle
fontsize: 14pt
header-includes:
  - |
    ```{=latex}
    \AddToHook{env/longtable/begin}{\def\hl#1{\colorbox{yellow}{#1}}}
    ```
---
The capital of France is [card-1 _____(city)]{.mark}, and of Italy [Rome]{.mark}.

| Country | Capital |
|---------|---------|
| Spain   | [_____]{.mark} |
| Peru    | [Lima]{.mark} |

A hint with brackets: [_____(a \[b\] c)]{.mark}, then [keyword 2][li] and [keyword 1][li].

[li]: https://example.com/li
