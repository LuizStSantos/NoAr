import { describe, expect, it } from 'vitest'

import { AuthFetchError } from '../authFetch'

function error(status: number, data: unknown): AuthFetchError {
    return new AuthFetchError(new Response(null, { status }), data)
}

describe('AuthFetchError', () => {
    it('tells a refused field and value in the interface language', () => {
        const value = error(
            400,
            'Failed to deserialize the JSON body into the target type: scte35.pid: invalid value: integer `99999`, expected u16 at line 1 column 2528',
        )
        const field = error(422, 'Failed to deserialize the JSON body into the target type: output.mode: missing field')

        expect(value.message).toBe('"99999" is not a valid value for "scte35.pid". Nothing was saved.')
        expect(field.message).toBe('The value of "output.mode" is not valid. Nothing was saved.')
        expect(value.status).toBe(400)
    })

    it("keeps the server's own message, or its detail", () => {
        expect(error(403, 'The current password is wrong').message).toBe('The current password is wrong')
        expect(error(409, { detail: 'Taken' }).message).toBe('Taken')
        expect(error(500, { error: 'Broken' }).message).toBe('Broken')
    })

    it('falls back to the status', () => {
        expect(error(502, '').message).toBe('Request failed with status 502')
        expect(error(500, { other: 1 }).message).toBe('Request failed with status 500')
    })
})
