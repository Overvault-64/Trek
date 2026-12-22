# What changed in the parser

The **reader** now takes a *cut-off* answer, ***both at once***, `inline code` and ~~old words~~.
See [the docs](https://example.com/a_b?c=1&d=2 "a title"), <https://example.com>, https://github.com/o/r/pull/1
and `src/reader.rs:12`. A line with a hard break  
goes on here, with a footnote[^1] and a picture ![a chart](chart.png).

## Steps

1. Read the file
   - with a nested item
     that runs over two lines
   - and a [link][later]
2. Write it back

   A paragraph inside the item.

- [x] done
- [ ] not done: `/tmp/a file.png`

> A quote
> > inside a quote
> - with a list

| Name | Size | Note |
|:-----|-----:|:----:|
| `a.rs` | 12 | **fine** |
| b \| c | 3 | <br/> two |
| é日本 | | 👩‍👩‍👧 |

```rust
fn main() {
    println!("{}", "hello"); // a comment
}
```

```diff
@@ -1,2 +1,2 @@
-old
+new
 same
```

~~~
$ cargo test
~~~

    indented code

The area is $\frac{a}{b} \cdot \sqrt{x^2 + y_1}$, and by itself:

$$
\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix} = \sum_{i=0}^{n} i
$$

\[ E = mc^2 \] and \( a < b \)

```trek-viz
{"type": "bars", "title": "Builds", "items": [{"label": "Mac", "value": 12}, {"label": "Linux", "value": 7.5}]}
```

```trek-html
<div style="color: red">A <b>page</b><script>let a = 1;</script></div>
```

```mermaid
graph TD
  A[Start] --> B{Ready?}
  B -->|yes| C
```

<details><summary>More</summary>

Hidden *words* and <mark>marked</mark> ones, <span style="color: #f00">red</span>, H<sub>2</sub>O.

</details>

<table>
  <tr><th>One</th><td colspan="2"><img src="a.png" width="20"/> two</td></tr>
</table>

<ul><li>one <ul><li>two</li></ul></li></ul>

***

Setext heading
==============

[^1]: The note, with `code`.
[later]: https://example.com/later 'Later'
