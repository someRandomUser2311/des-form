import { describe, expect, it } from 'vitest';
import { boxValue, firstFamily, hexColor, styleGroups } from './styles.ts';

describe('inspector styles', () => {
	it('formats values', () => {
		expect(hexColor('rgb(31, 27, 22)')).toBe('#1f1b16');
		expect(hexColor('rgba(31, 27, 22, 0.5)')).toBe('rgba(31, 27, 22, 0.5)');
		expect(hexColor('currentcolor')).toBe('currentcolor');
		expect(firstFamily('"Instrument Serif", Georgia, serif')).toBe('Instrument Serif');
		expect(boxValue('16px 16px 16px 16px')).toBe('16px');
		expect(boxValue('0px 24px 0px 24px')).toBe('0 24px');
		expect(boxValue('8px 12px 4px')).toBe('8px 12px 4px');
		expect(boxValue('1px 2px 3px 4px')).toBe('1px 2px 3px 4px');
	});

	it('groups what matters and skips defaults', () => {
		const groups = styleGroups(
			{
				display: 'flex',
				position: 'static',
				margin: '0px 0px 0px 0px',
				padding: '24px 32px 24px 32px',
				gap: '12px',
				'flex-direction': 'row',
				'justify-content': 'normal',
				'align-items': 'center',
				'font-family': '"Inter", sans-serif',
				'font-size': '16px',
				'font-weight': '600',
				'line-height': '24px',
				'letter-spacing': 'normal',
				'text-align': 'start',
				color: 'rgb(31, 27, 22)',
				'background-color': 'rgba(0, 0, 0, 0)',
				'background-image': 'none',
				border: '0px none rgb(31, 27, 22)',
				'border-radius': '8px',
				'box-shadow': 'none',
				opacity: '1',
				overflow: 'visible',
				'z-index': 'auto'
			},
			{ x: 0, y: 0, w: 320.4, h: 48 }
		);
		const flat = Object.fromEntries(groups.flatMap((g) => g.rows.map((r) => [`${g.title}/${r.label}`, r.value])));
		expect(flat).toEqual({
			'Layout/Display': 'flex',
			'Layout/Size': '320 × 48',
			'Layout/Padding': '24px 32px',
			'Layout/Gap': '12px',
			'Layout/Direction': 'row',
			'Layout/Align': 'center',
			'Typography/Font': 'Inter',
			'Typography/Size · weight': '16px · 600',
			'Typography/Line height': '24px',
			'Typography/Color': '#1f1b16',
			'Fill & border/Radius': '8px'
		});
		expect(groups.find((g) => g.title === 'Typography')?.rows.find((r) => r.label === 'Color')?.color).toBe('rgb(31, 27, 22)');
	});
});
