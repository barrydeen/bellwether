<script lang="ts">
  import { marked } from 'marked';
  import DOMPurify from 'dompurify';

  interface Props {
    markdown: string;
    class?: string;
  }

  let { markdown, class: className = '' }: Props = $props();

  let html = $derived.by(() => {
    if (!markdown) return '';
    const rendered = marked.parse(markdown, { gfm: true, breaks: false }) as string;
    return DOMPurify.sanitize(rendered);
  });
</script>

<div class="report-prose {className}">
  {@html html}
</div>
