import { Fragment, type ReactNode } from "react";
import { Code, Heading, Strong, Text } from "@radix-ui/themes";

const listItem = /^( *)(?:(\d{1,9})[.)]|[-+*])\s+(.+)$/;
const versionHeading = /^v\d+\.\d+\.\d+(?:-[\w.-]+)?(?:\+[\w.-]+)?$/;

function inline(text: string): ReactNode[] {
  return text.split(/(\*\*[^*]+\*\*|`[^`]+`)/g).map((part, index) => {
    if (index % 2 === 0) return part;
    return part.startsWith("`")
      ? <Code key={index} variant="soft">{part.slice(1, -1)}</Code>
      : <Strong key={index}>{part.slice(2, -2)}</Strong>;
  });
}

export function UpdateLogMarkdown({ body }: { body: string }) {
  const lines = body.split(/\r?\n/);
  let index = 0;

  function renderList(first: RegExpMatchArray) {
    const indent = first[1].length;
    const ordered = first[2] !== undefined;
    const items: ReactNode[] = [];
    let item = first;
    while (item[1].length === indent && (item[2] !== undefined) === ordered) {
      const key = index++;
      const nested: ReactNode[] = [];
      let next = lines[index]?.match(listItem);
      while (next && next[1].length > indent) {
        const nestedKey = index;
        nested.push(<Fragment key={nestedKey}>{renderList(next)}</Fragment>);
        next = lines[index]?.match(listItem);
      }
      items.push(<li key={key}>{inline(item[3])}{nested}</li>);
      if (!next) break;
      item = next;
    }
    return ordered ? <ol start={Number(first[2])}>{items}</ol> : <ul>{items}</ul>;
  }

  const blocks: ReactNode[] = [];
  let paragraph: string[] = [];
  function flushParagraph() {
    if (!paragraph.length) return;
    blocks.push(<Text as="p" key={blocks.length}>{inline(paragraph.join(" "))}</Text>);
    paragraph = [];
  }

  while (index < lines.length) {
    const line = lines[index].trim();
    const item = lines[index].match(listItem);
    const heading = /^#{1,6}\s+(.+)$/.exec(line);

    if (item) {
      flushParagraph();
      blocks.push(<Fragment key={blocks.length}>{renderList(item)}</Fragment>);
      continue;
    }
    if (!line || heading || versionHeading.test(line)) {
      flushParagraph();
      if (versionHeading.test(line)) {
        blocks.push(<Heading as="h2" size="3" className="update-log-version" key={blocks.length}>{line}</Heading>);
      } else if (heading) {
        blocks.push(<Heading as="h3" size="2" key={blocks.length}>{inline(heading[1])}</Heading>);
      }
    } else {
      paragraph.push(line);
    }
    index++;
  }
  flushParagraph();

  return <div className="update-log-notes">{blocks}</div>;
}
