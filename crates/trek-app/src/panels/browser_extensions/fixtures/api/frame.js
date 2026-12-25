// In the extension's frame in a page: word to the page that it runs, and from where.
if (parent !== window) parent.postMessage('fixture frame', '*');
