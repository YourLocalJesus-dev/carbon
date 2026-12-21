function findPageText(term, step) {
    const selection = window.getSelection()
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT)
    const expression = new RegExp(term.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'gi')
    const matches = []
    let current = -1
    for (let node; (node = walker.nextNode());) {
        const parent = node.parentElement
        if (!parent || parent.closest('script,style,noscript,textarea,select,[hidden]')) continue
        expression.lastIndex = 0
        let match
        while ((match = expression.exec(node.data))) {
            const range = document.createRange()
            range.setStart(node, match.index)
            range.setEnd(node, expression.lastIndex)
            // Servo can return an empty range rectangle for text below the viewport.
            if (!parent.getClientRects().length || getComputedStyle(parent).visibility !== 'visible') continue
            if (selection.anchorNode === node && selection.anchorOffset === match.index) current = matches.length
            matches.push(range)
        }
    }
    if (!matches.length) return 'No matches'
    const index = current < 0 || step === 0 ? 0 : (current + step + matches.length) % matches.length
    const range = matches[index]
    selection.removeAllRanges()
    selection.addRange(range)
    range.startContainer.parentElement.scrollIntoView({block: 'center'})
    return (index + 1) + ' of ' + matches.length
}
