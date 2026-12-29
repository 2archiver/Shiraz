/**
 * The console's rows, in blocks the page can lay out one by one.
 *
 * Shiraz 3.9: every new line used to have all rows laid out again. With 6,800 of them that took a fifth of a second a line on an i7-10750H while the
 * game loaded, so the log ran 18 seconds behind the game and kept a processor core busy beside it. A block that is not in view is not laid out
 * (`content-visibility` in style.css), and a new line changes the last block only.
 */
export const ROWS_IN_A_BLOCK = 200

export class LogRows<Line> {
  private count = 0
  private readonly output: HTMLElement
  private readonly row: (line: Line) => HTMLElement
  private readonly most: number

  constructor(output: HTMLElement, row: (line: Line) => HTMLElement, most: number) {
    this.output = output
    this.row = row
    this.most = most
  }

  /** How many rows are there. */
  get length(): number {
    return this.count
  }

  /** Puts `lines` below the others; past the most there may be, the oldest blocks go. */
  add(lines: readonly Line[]): void {
    let at = 0
    while (at < lines.length) {
      let block = this.output.lastElementChild as HTMLElement | null
      if (!block || block.childElementCount >= ROWS_IN_A_BLOCK) {
        block = document.createElement('div')
        block.className = 'log-block'
        this.output.append(block)
      }
      const some = lines.slice(at, at + ROWS_IN_A_BLOCK - block.childElementCount)
      const rows = document.createDocumentFragment()
      for (const line of some) rows.append(this.row(line))
      block.append(rows)
      at += some.length
      this.count += some.length
    }
    for (;;) {
      const oldest = this.output.firstElementChild
      if (!oldest || oldest === this.output.lastElementChild || this.count - oldest.childElementCount < this.most) return
      this.count -= oldest.childElementCount
      oldest.remove()
    }
  }
}
