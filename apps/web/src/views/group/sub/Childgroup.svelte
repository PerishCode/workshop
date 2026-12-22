<script lang="ts">
import { Card, Line, Tag, Text } from "@workshop/components";
import type { Group } from "@workshop/client";
import { groupretired, tone } from "../../../lib/format";
let { group, agents, live, open }: { group: Group; agents: number; live: boolean; open: () => void } = $props();
</script>
<Card compact onclick={open} label={group.title}>
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Text kind="heading" as="span">{group.title}</Text>
    <Line gap="0.3rem">
      <Tag tone={groupretired(group) ? "neutral" : tone(group.status)} dot={live}
        >{groupretired(group) ? "retired" : group.status}</Tag
      >
      <Tag>{agents} {agents === 1 ? "agent" : "agents"}</Tag>
    </Line>
  </Line>
</Card>
