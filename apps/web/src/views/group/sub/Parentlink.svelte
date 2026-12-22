<script lang="ts">
import { Button, Card, Line, Text } from "@workshop/components";
import type { Group } from "@workshop/client";
let { group, open }: { group: Group; open: () => void } = $props();
</script>
<Card compact>
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Text kind="muted">Sub-group of {group.title}</Text>
    <Button size="sm" kind="ghost" label="Open parent" onclick={open} />
  </Line>
</Card>
