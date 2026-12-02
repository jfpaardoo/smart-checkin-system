package org.springframework.samples.smartcheckin.exports;

import static org.junit.jupiter.api.Assertions.*;

import org.junit.jupiter.api.Test;
import org.springframework.samples.smartcheckin.formation.FormationService;

class SignatureImageHelperTests {

    @Test
    void extractSignaturePngReturnsEmptyForAdminManualCheckoutMarker() {
        SignatureImageHelper helper = new SignatureImageHelper(null);
        byte[] result = helper.extractSignaturePng(FormationService.ADMIN_MANUAL_CHECKOUT_MARKER);
        assertNotNull(result);
        assertEquals(0, result.length);
    }

    @Test
    void extractSignaturePngReturnsEmptyForBlankSignature() {
        SignatureImageHelper helper = new SignatureImageHelper(null);
        assertEquals(0, helper.extractSignaturePng(null).length);
        assertEquals(0, helper.extractSignaturePng("   ").length);
    }
}
