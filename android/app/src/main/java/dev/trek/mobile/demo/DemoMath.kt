package dev.trek.mobile.demo

/** The question the maths thread (`t-math`) starts with, the iPhone demo's words. */
internal const val MATH_ASK = "Explain Bayes’ rule with the numbers from the screening example, and give me a little calculator for it."

/**
 * An answer with maths in every form the computer typesets: inline and display, matrices, cases,
 * one command Trek doesn't know, and prices that stay prose.
 */
internal val MATH_ANSWER = """
## Bayes’ rule

For a test ${'$'}T${'$'} and a condition ${'$'}\theta${'$'}, the chance you have it once the test says so is \(P(\theta=1 \mid T=+)\):

${'$'}${'$'}
P(\theta \mid T) = \frac{P(T \mid \theta)\,P(\theta)}{\sum_{\theta'} P(T \mid \theta')\,P(\theta')}
${'$'}${'$'}

With a prevalence of ${'$'}p = 0.001${'$'}, a sensitivity of ${'$'}0.99${'$'} and a false-positive rate of ${'$'}\alpha = 0.06${'$'}:

\[ P(\theta=1\mid T=+) = \frac{0.99 \times 0.001}{0.99 \times 0.001 + 0.06 \times 0.999} \approx \boxed{0.0162} \]

So under **2%**, even after a positive test. The screening costs ${'$'}5 and the follow-up ${'$'}10, which is why it's done in that order.

- Newton's step: ${'$'}x_{n+1} = x_n - \frac{f(x_n)}{f'(x_n)}${'$'}, with ${'$'}\sqrt{2} \approx 1.4142${'$'}
- Accents: ${'$'}\hat\theta${'$'}, ${'$'}\bar{x}${'$'}, ${'$'}\vec{v}${'$'}, and ${'$'}\alpha \le \beta \ne \gamma${'$'}
- Euler: ${'$'}e^{i\pi} + 1 = 0${'$'}, and the ${'$'}n${'$'}th term of ${'$'}\sum_{k=1}^{n} k = \frac{n(n+1)}{2}${'$'}

${'$'}${'$'}\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}, \qquad \lim_{n\to\infty}\left(1 + \frac{1}{n}\right)^n = e${'$'}${'$'}

${'$'}${'$'}
A = \begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}, \quad |x| = \begin{cases} x & x \ge 0 \\ -x & x < 0 \end{cases}
${'$'}${'$'}

And one this renderer doesn't know: ${'$'}\weirdmacro{x}${'$'}.
""".trim()
