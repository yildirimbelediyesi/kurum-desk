package service

import (
	"context"
	"errors"
	"fmt"

	"gorm.io/gorm"
	"quickdesk/signaling/internal/models"
)

const maxOIDCNameRunes = 48 // leaves room for a " (12)" suffix in 64 chars

// LoginByOIDC returns the account tied to a Keycloak subject, creating it on
// first sign-in. Accounts are matched by subject only: linking by name or
// e-mail would let one person take over another's account.
func (s *UserService) LoginByOIDC(ctx context.Context, id *OIDCIdentity) (*models.User, error) {
	db := s.db.WithContext(ctx)
	find := func() (*models.User, error) {
		var u models.User
		if err := db.Where("oidc_subject = ?", id.Subject).First(&u).Error; err != nil {
			return nil, err
		}
		if !u.Status {
			return nil, ErrAccountDisabled
		}
		return &u, nil
	}
	u, err := find()
	if !errors.Is(err, gorm.ErrRecordNotFound) {
		return u, err
	}

	name := []rune(id.Name)
	if len(name) == 0 {
		name = []rune("Teknisyen")
	}
	if len(name) > maxOIDCNameRunes {
		name = name[:maxOIDCNameRunes]
	}
	subject := id.Subject
	for n := 1; n <= 50; n++ {
		candidate := string(name)
		if n > 1 {
			candidate = fmt.Sprintf("%s (%d)", candidate, n)
		}
		var taken int64
		if err := db.Model(&models.User{}).Where("username = ?", candidate).Count(&taken).Error; err != nil {
			return nil, err
		}
		if taken > 0 {
			continue
		}
		// No password: this account can only be entered through Keycloak.
		created := &models.User{Username: candidate, OIDCSubject: &subject, Level: "V1", ChannelType: "全球", Status: true}
		if err := db.Create(created).Error; err == nil {
			return created, nil
		}
		// Lost a race for the name or for this same person's first sign-in.
		if existing, err := find(); !errors.Is(err, gorm.ErrRecordNotFound) {
			return existing, err
		}
	}
	return nil, ErrUsernameTaken
}
