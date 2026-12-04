<script lang="ts">
	/** A CSS-drawn layout sketch for a library card (the item's `sketch` key). */
	let { kind }: { kind: string } = $props();
	const T = [80, 60, 70, 50];
</script>

<div class="sk-wrap" aria-hidden="true">
	{#if kind === 'editorial'}
		<div class="sk">
			<div class="r"><span class="h" style:width="30%" style:height="6px"></span><span class="f"></span><span class="t" style:width="20%"></span></div>
			<span class="t" style:width="100%" style:height="1px"></span>
			<div class="r f">
				<div class="c f"><span class="h" style:width="90%" style:height="12px"></span><span class="h" style:width="70%" style:height="12px"></span><span class="t" style:width="95%"></span><span class="t" style:width="90%"></span><span class="t" style:width="80%"></span></div>
				<span class="b" style:width="42%"></span>
			</div>
		</div>
	{:else if kind === 'split'}
		<div class="sk">
			<div class="r"><span class="a" style:width="10%" style:height="6px"></span><span class="f"></span><span class="a" style:width="10%" style:height="8px"></span></div>
			<div class="r f mid">
				<div class="c f"><span class="h" style:width="85%"></span><span class="h" style:width="60%"></span><span class="t" style:width="80%"></span><span class="t" style:width="70%"></span><div class="r"><span class="a" style:width="24%" style:height="9px"></span><span class="b" style:width="24%" style:height="9px"></span></div></div>
				<span class="b f round" style:height="80%"></span>
			</div>
		</div>
	{:else if kind === 'dash'}
		<div class="sk dark row0">
			<div class="c side">{#each T as w, i (i)}<span class="t" style:width="{w}%"></span>{/each}</div>
			<div class="c f pad">
				<div class="r">{#each [0, 1, 2, 3] as i (i)}<span class="b f" style:height="20px"></span>{/each}</div>
				<div class="r f"><span class="b f chart"></span><span class="b" style:width="32%"></span></div>
				<span class="b" style:height="18px"></span>
			</div>
		</div>
	{:else if kind === 'deck'}
		<div class="sk canvas row0 deck">
			<div class="c" style:width="18%">{#each [0, 1, 2, 3] as i (i)}<span class="b paper" style:height="16px"></span>{/each}</div>
			<div class="f slide">
				<span class="a" style:width="10%" style:height="3px"></span><span class="h" style:width="70%" style:height="10px"></span><span class="h" style:width="50%" style:height="10px"></span>
				<div class="r end">{#each [0, 1, 2] as i (i)}<span class="b f" style:height="22px"></span>{/each}</div>
			</div>
		</div>
	{:else if kind === 'bento'}
		<div class="sk">
			<span class="h" style:width="40%" style:align-self="center"></span>
			<div class="r f"><span class="b round" style:flex="2"></span><div class="c f"><span class="a f round soft"></span><span class="b f round"></span></div></div>
			<div class="r" style:height="26%"><span class="b f round"></span><span class="b round" style:flex="2"></span></div>
		</div>
	{:else if kind === 'mobile'}
		<div class="sk canvas row0 phones">
			{#each [0, 1, 2] as i (i)}
				<div class="phone"><span class="b round" style:height="{i === 1 ? 40 : 30}%"></span><span class="h" style:width="70%" style:height="5px"></span><span class="t" style:width="90%"></span><span class="t" style:width="60%"></span><span class="a end" style:height="8px"></span></div>
			{/each}
		</div>
	{:else if kind === 'email'}
		<div class="sk canvas center">
			<div class="mail"><span class="b" style:width="30%" style:height="6px" style:align-self="center"></span><span class="b" style:height="34%"></span><span class="h" style:width="70%" style:height="6px"></span><span class="t" style:width="95%"></span><span class="t" style:width="85%"></span><span class="a end" style:width="34%" style:height="9px" style:align-self="center"></span></div>
		</div>
	{:else if kind === 'pricing'}
		<div class="sk">
			<span class="h" style:width="36%" style:align-self="center"></span><span class="t" style:width="30%" style:align-self="center"></span>
			<div class="r f" style:margin-top="6px">
				{#each [0, 1, 2] as i (i)}
					<div class="c f plan" class:hot={i === 1}><span class="t" style:width="40%"></span><span class="h" style:width="50%" style:height="9px"></span><span class="t" style:width="80%"></span><span class="t" style:width="70%"></span><span class="{i === 1 ? 'a' : 'b'} end" style:height="8px"></span></div>
				{/each}
			</div>
		</div>
	{:else if kind === 'event'}
		<div class="sk dark poster">
			<span class="t pink" style:width="20%"></span><span class="h" style:width="70%" style:height="14px"></span><span class="h" style:width="50%" style:height="14px"></span>
			<div class="r" style:margin-top="6px"><span class="a pinkbg" style:width="60px" style:height="10px"></span><span class="b" style:width="60px" style:height="10px"></span></div>
		</div>
	{:else if kind === 'case'}
		<div class="sk">
			<div class="r"><span class="t" style:width="14%"></span><span class="f"></span><span class="t" style:width="10%"></span></div>
			<span class="h" style:width="55%" style:height="10px" style:margin-top="4px"></span><span class="t" style:width="40%"></span>
			<span class="b f round"></span>
			<div class="r">{#each [0, 1, 2] as i (i)}<div class="c f"><span class="t" style:width="85%"></span><span class="t" style:width="60%"></span></div>{/each}</div>
		</div>
	{:else}
		<div class="sk">
			<div class="r"><span class="b" style:width="18%" style:height="6px"></span><span class="f"></span><span class="t" style:width="8%"></span><span class="t" style:width="8%"></span><span class="t" style:width="8%"></span></div>
			<div class="c hero"><span class="h" style:width="62%"></span><span class="h" style:width="44%"></span><span class="t" style:width="50%"></span><span class="a" style:width="16%" style:height="9px" style:margin-top="4px"></span></div>
			<div class="r end">{#each [0, 1, 2] as i (i)}<span class="b f" style:height="26px"></span>{/each}</div>
		</div>
	{/if}
</div>

<style>
	.sk-wrap {
		position: absolute;
		inset: 0;
	}
	.sk {
		position: absolute;
		inset: 0;
		padding: 12px 14px;
		display: flex;
		flex-direction: column;
		gap: 6px;
		background: var(--surface);
	}
	.sk span {
		display: block;
	}
	.b {
		background: var(--surface-3);
		border-radius: 3px;
	}
	.t {
		background: var(--text-3);
		opacity: 0.5;
		height: 4px;
		border-radius: 2px;
	}
	.h {
		background: var(--text);
		opacity: 0.8;
		height: 8px;
		border-radius: 2px;
	}
	.a {
		background: var(--accent);
		border-radius: 3px;
	}
	.r {
		display: flex;
		gap: 6px;
	}
	.c {
		display: flex;
		flex-direction: column;
		gap: 5px;
	}
	.f {
		flex: 1;
	}
	.round {
		border-radius: 6px;
	}
	.end {
		margin-top: auto;
	}
	.mid {
		align-items: center;
	}
	.hero {
		align-items: center;
		margin-top: 10px;
		gap: 6px;
	}
	.dark {
		background: #15161a;
	}
	.dark .b {
		background: #262830;
	}
	.dark .t {
		background: #9aa0ad;
	}
	.dark .h {
		background: #f2f2f2;
	}
	.row0 {
		flex-direction: row;
		padding: 0;
	}
	.side {
		width: 18%;
		padding: 10px 8px;
		background: #1c1e25;
	}
	.pad {
		padding: 10px;
	}
	.chart {
		background: linear-gradient(180deg, transparent 40%, #22d3ee55);
	}
	.canvas {
		background: var(--canvas);
	}
	.deck {
		padding: 10px;
		gap: 8px;
	}
	.paper {
		background: var(--surface);
	}
	.slide {
		background: var(--surface);
		border-radius: 4px;
		padding: 12px;
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.soft {
		opacity: 0.85;
	}
	.phones {
		justify-content: center;
		gap: 10px;
		padding: 10px;
	}
	.phone {
		width: 22%;
		background: var(--surface);
		border-radius: 8px;
		padding: 8px 6px;
		display: flex;
		flex-direction: column;
		gap: 4px;
		box-shadow: var(--shadow-sm);
	}
	.phone .end {
		border-radius: 4px;
	}
	.center {
		align-items: center;
	}
	.mail {
		width: 58%;
		height: 100%;
		background: var(--surface);
		border-radius: 4px;
		padding: 10px;
		display: flex;
		flex-direction: column;
		gap: 5px;
	}
	.plan {
		border: 1px solid var(--border);
		border-radius: 5px;
		padding: 7px;
	}
	.plan.hot {
		border-color: var(--accent);
	}
	.poster {
		justify-content: center;
		align-items: flex-start;
		padding: 16px;
		background: linear-gradient(135deg, #1b1530, #3b1d5e);
	}
	.pink {
		background: #f0abfc;
	}
	.pinkbg {
		background: #f0abfc;
	}
</style>
