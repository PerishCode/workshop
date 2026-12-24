<script lang="ts">
import { Card, Line, Tag, Text } from "@workshop/components";

let {
  groupid,
  group,
  summary,
  created,
  kind,
  onclick,
}: {
  groupid: string;
  group?: string;
  summary: string;
  created: string;
  kind?: string;
  onclick?: (id: string) => void;
} = $props();
</script>

<Card compact onclick={() => onclick?.(groupid)} label={summary}>
  <Line flow="fold" justify="space-between" gap="0.45rem"
    ><Tag tone="warn">{kind ?? "decision"}</Tag><Text kind="muted">{group ?? groupid}</Text
    ><Text kind="muted">{created}</Text></Line
  >
  <Text clamp title={summary}>{summary}</Text>
</Card>
